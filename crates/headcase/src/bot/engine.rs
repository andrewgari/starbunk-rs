//! Discord-free orchestration.
//!
//! [`Engine`] owns the tables and solo games, turns every action into
//! [`GameEvent`]s, renders them, and hands the posts to an [`Outbox`]. All
//! ids are `u64`, so the full flow (including the spectator thread) is
//! tested with a recording outbox in `tests/engine_flow.rs`.
//!
//! # Locking
//!
//! `tables` and `solos` are `std::sync::Mutex`es that are **never held
//! across an `.await`**: lock, run the synchronous game call, render the
//! posts, unlock, then do Discord I/O. `order` (a tokio mutex) serialises
//! the sending of posts so a channel's messages appear in event order.

mod lobby;
mod solo;
mod sweep;
mod turns;

use super::outbox::{OutMsg, Outbox};
use super::render;
use crate::game::{Game, GameError, GameEvent, Tables};
use crate::solo::{Oracle, SoloGame};
use crate::store::Librarian;
use rand::rngs::StdRng;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// Text for the person who acted, shown only to them.
pub type Reply = String;

/// Engine settings.
#[derive(Debug, Clone)]
pub struct EngineConfig {
    /// Delete the spectator thread at game end (otherwise archive and lock it).
    pub delete_threads: bool,
    /// Tables untouched this long are closed by [`Engine::sweep`].
    pub idle: Duration,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            delete_threads: false,
            idle: Duration::from_secs(2 * 60 * 60),
        }
    }
}

/// One Discord side effect, decided under the lock and performed after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Post {
    Send {
        channel: u64,
        msg: OutMsg,
    },
    Edit {
        channel: u64,
        message: u64,
        msg: OutMsg,
    },
    Close {
        thread: u64,
    },
}

/// The game engine.
pub struct Engine {
    tables: Mutex<Tables>,
    solos: Mutex<HashMap<u64, SoloGame>>,
    librarian: Arc<Librarian>,
    outbox: Arc<dyn Outbox>,
    oracle: Option<Arc<dyn Oracle>>,
    rng: Mutex<StdRng>,
    order: tokio::sync::Mutex<()>,
    config: EngineConfig,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Engine {
    pub fn new(
        librarian: Arc<Librarian>,
        outbox: Arc<dyn Outbox>,
        oracle: Option<Arc<dyn Oracle>>,
        rng: StdRng,
        config: EngineConfig,
    ) -> Self {
        Self {
            tables: Mutex::new(Tables::default()),
            solos: Mutex::new(HashMap::new()),
            librarian,
            outbox,
            oracle,
            rng: Mutex::new(rng),
            order: tokio::sync::Mutex::new(()),
            config,
        }
    }

    pub fn librarian(&self) -> &Arc<Librarian> {
        &self.librarian
    }

    /// Perform posts in order. Failures are logged, not returned: the game
    /// state has already moved on.
    pub(crate) async fn perform(&self, posts: Vec<Post>) {
        let _order = self.order.lock().await;
        for post in posts {
            let res = match post {
                Post::Send { channel, msg } => self.outbox.send(channel, msg).await.map(|_| ()),
                Post::Edit {
                    channel,
                    message,
                    msg,
                } => self.outbox.edit(channel, message, msg).await,
                Post::Close { thread } => {
                    self.outbox
                        .close_thread(thread, self.config.delete_threads)
                        .await
                }
            };
            if let Err(e) = res {
                tracing::error!(bot = "headcase", err = %e, "discord post failed");
            }
        }
    }

    /// Run `f` on the game in `channel`, render its events, and remove the
    /// table if the game finished. Returns the posts to perform.
    pub(crate) fn with_game(
        &self,
        channel: u64,
        f: impl FnOnce(&mut Game) -> Result<Vec<GameEvent>, GameError>,
    ) -> Result<Vec<Post>, GameError> {
        let mut tables = lock(&self.tables);
        let game = tables.game_mut(channel)?;
        let events = f(game)?;
        let posts = render_events(game, channel, &events);
        if game.finished {
            tables.remove(channel);
        }
        Ok(posts)
    }
}

/// Render events into channel and spectator-thread posts.
pub(crate) fn render_events(game: &Game, channel: u64, events: &[GameEvent]) -> Vec<Post> {
    let mut posts = Vec::new();
    for ev in events {
        if let Some(msg) = render::public(game, channel, ev) {
            posts.push(Post::Send { channel, msg });
        }
        if let Some(thread) = game.spectator_thread {
            if let Some(text) = render::spectator(game, ev) {
                posts.push(Post::Send {
                    channel: thread,
                    msg: OutMsg::text(text),
                });
            }
            if matches!(ev, GameEvent::Finished { .. }) {
                posts.push(Post::Close { thread });
            }
        }
    }
    posts
}
