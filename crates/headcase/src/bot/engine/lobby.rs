//! Opening, joining, starting, watching and ending a table.

use super::{lock, render_events, Engine, Post, Reply};
use crate::bot::outbox::OutMsg;
use crate::bot::render;
use crate::game::{GameError, GameEvent, Lobby, Table, Viewer};

impl Engine {
    /// `/headcase new [pool]`: open a lobby with the caller as host.
    #[tracing::instrument(skip(self, name))]
    pub async fn new_lobby(
        &self,
        channel: u64,
        host: u64,
        name: &str,
        pool: Option<String>,
    ) -> Reply {
        let lib = self.librarian.snapshot().await;
        if lib.resolve_pool(pool.as_deref()).is_none() {
            return format!(
                "I couldn't find a bundle or deck called \"{}\". `/headcase decks` lists them.",
                pool.unwrap_or_default()
            );
        }
        let msg = {
            let mut tables = lock(&self.tables);
            match tables.open(channel, Lobby::new(host, name.to_string(), pool)) {
                Ok(lobby) => render::lobby(lobby, channel),
                Err(e) => return e.to_string(),
            }
        };
        let _order = self.order.lock().await;
        match self.outbox.send(channel, msg).await {
            Ok(id) => {
                if let Ok(l) = lock(&self.tables).lobby_mut(channel) {
                    l.message = Some(id);
                }
                "Table's open. Get your friends to press Join.".into()
            }
            Err(e) => {
                tracing::error!(bot = "headcase", err = %e, "failed to post lobby");
                lock(&self.tables).remove(channel);
                "I couldn't post in this channel. Check my permissions here.".into()
            }
        }
    }

    fn lobby_edit(
        &self,
        channel: u64,
        f: impl FnOnce(&mut Lobby) -> Result<bool, GameError>,
    ) -> Result<Vec<Post>, GameError> {
        let mut tables = lock(&self.tables);
        let lobby = tables.lobby_mut(channel)?;
        let empty = f(lobby)?;
        let message = lobby.message;
        let msg = if empty {
            OutMsg::text("This Headcase table closed: everyone left.")
        } else {
            render::lobby(lobby, channel)
        };
        if empty {
            tables.remove(channel);
        }
        Ok(message
            .map(|m| Post::Edit {
                channel,
                message: m,
                msg,
            })
            .into_iter()
            .collect())
    }

    /// Join the lobby (button or `/headcase join`).
    pub async fn join(&self, channel: u64, user: u64, name: &str) -> Reply {
        match self.lobby_edit(channel, |l| l.join(user, name.to_string()).map(|_| false)) {
            Ok(posts) => {
                self.perform(posts).await;
                "You're in!".into()
            }
            Err(GameError::GameAlreadyHere) => {
                "This game has already started. Press Spectate to watch it.".into()
            }
            Err(e) => e.to_string(),
        }
    }

    /// Leave the lobby.
    pub async fn leave(&self, channel: u64, user: u64) -> Reply {
        match self.lobby_edit(channel, |l| l.leave(user)) {
            Ok(posts) => {
                self.perform(posts).await;
                "You've left the table.".into()
            }
            Err(GameError::GameAlreadyHere) => {
                "The game has started. Use `/headcase giveup` to stop guessing.".into()
            }
            Err(e) => e.to_string(),
        }
    }

    /// Host deals: post the opening clues, then open the spectator thread.
    #[tracing::instrument(skip(self))]
    pub async fn start(&self, channel: u64, user: u64) -> Reply {
        let lib = self.librarian.snapshot().await;
        let (mut posts, spectators, opening) = {
            let mut tables = lock(&self.tables);
            let mut rng = lock(&self.rng);
            let lobby_message = match tables.get(channel) {
                Some(Table::Lobby(l)) => l.message,
                _ => None,
            };
            let (game, opening) = match tables.start(channel, user, &lib, &mut *rng) {
                Ok(x) => x,
                Err(e) => return e.to_string(),
            };
            let mut posts = Vec::new();
            if let Some(m) = lobby_message {
                let names: Vec<_> = game.players.iter().map(|p| render::esc(&p.name)).collect();
                posts.push(Post::Edit {
                    channel,
                    message: m,
                    msg: OutMsg::text(format!("**Headcase** is under way: {}.", names.join(", "))),
                });
            }
            posts.push(Post::Send {
                channel,
                msg: render::opening(game),
            });
            posts.extend(render_events(game, channel, std::slice::from_ref(&opening)));
            (
                posts,
                game.spectators.iter().copied().collect::<Vec<_>>(),
                opening,
            )
        };
        let thread = self.open_board(channel, &opening).await;
        if let Some(thread) = thread {
            for s in spectators {
                if let Err(e) = self.outbox.add_to_thread(thread, s).await {
                    tracing::warn!(bot = "headcase", err = %e, "couldn't add spectator");
                }
            }
        } else {
            posts.push(Post::Send {
                channel,
                msg: OutMsg::text(
                    "I couldn't open the spectator thread (I need permission to create private threads). \
                     Spectators can still use `/headcase peek`.",
                ),
            });
        }
        self.perform(posts).await;
        "Dealt! Use `/headcase peek` to see everyone else's character.".into()
    }

    /// Open the private spectator thread and post the board, followed by
    /// the thread's line for the opening event (the game existed before the
    /// thread did, so that event wasn't sent there).
    async fn open_board(&self, channel: u64, opening: &GameEvent) -> Option<u64> {
        let thread = match self
            .outbox
            .open_private_thread(channel, "Headcase spectators")
            .await
        {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!(bot = "headcase", err = %e, "couldn't open spectator thread");
                return None;
            }
        };
        let board = {
            let mut tables = lock(&self.tables);
            let game = tables.game_mut(channel).ok()?;
            game.spectator_thread = Some(thread);
            let mut posts = vec![Post::Send {
                channel: thread,
                msg: OutMsg::text(render::board(game)),
            }];
            if let Some(line) = render::spectator(game, opening) {
                posts.push(Post::Send {
                    channel: thread,
                    msg: OutMsg::text(line),
                });
            }
            posts
        };
        self.perform(board).await;
        Some(thread)
    }

    /// Watch: join the spectator thread (or queue up before the deal).
    pub async fn spectate(&self, channel: u64, user: u64) -> Reply {
        let thread = {
            let mut tables = lock(&self.tables);
            if let Ok(lobby) = tables.lobby_mut(channel) {
                return match lobby.spectate(user) {
                    Ok(()) => {
                        "You'll be added to the spectator thread when the game starts.".into()
                    }
                    Err(e) => e.to_string(),
                };
            }
            let game = match tables.game_mut(channel) {
                Ok(g) => g,
                Err(e) => return e.to_string(),
            };
            if game.is_player(user) {
                return GameError::PlayersCantSpectate.to_string();
            }
            game.spectators.insert(user);
            game.spectator_thread
        };
        let Some(thread) = thread else {
            return "There's no spectator thread for this game, but `/headcase peek` shows you everything.".into();
        };
        match self.outbox.add_to_thread(thread, user).await {
            Ok(()) => format!("You're in the spectator thread: <#{thread}>"),
            Err(e) => {
                tracing::warn!(bot = "headcase", err = %e, "couldn't add spectator");
                "I couldn't add you to the spectator thread. `/headcase peek` still shows you everything.".into()
            }
        }
    }

    /// `/headcase peek`: players see everyone else; anyone else sees all.
    pub fn peek(&self, channel: u64, user: u64) -> Reply {
        let tables = lock(&self.tables);
        match tables.game(channel) {
            Some(g) => {
                let viewer = if g.is_player(user) {
                    Viewer::Player(user)
                } else {
                    Viewer::Spectator
                };
                render::peek(g, viewer)
            }
            None => GameError::NoGameHere.to_string(),
        }
    }

    /// End the table now. Host, or a server admin (`is_admin`).
    pub async fn end(&self, channel: u64, user: u64, is_admin: bool) -> Reply {
        let posts = {
            let mut tables = lock(&self.tables);
            let host = match tables.get(channel) {
                Some(Table::Lobby(l)) => l.host,
                Some(Table::Game(g)) => g.host,
                None => return GameError::NoGameHere.to_string(),
            };
            if user != host && !is_admin {
                return GameError::NotHost.to_string();
            }
            match tables.remove(channel) {
                Some(Table::Game(mut g)) => {
                    let events = g.end();
                    render_events(&g, channel, &events)
                }
                Some(Table::Lobby(l)) => l
                    .message
                    .map(|m| Post::Edit {
                        channel,
                        message: m,
                        msg: OutMsg::text("This Headcase table was closed."),
                    })
                    .into_iter()
                    .collect(),
                None => Vec::new(),
            }
        };
        self.perform(posts).await;
        "Ended.".into()
    }
}
