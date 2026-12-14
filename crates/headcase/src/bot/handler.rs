//! The serenity [`EventHandler`] for Headcase.

mod commands;
mod components;
mod reply;

use super::discord_outbox::DiscordOutbox;
use super::engine::{Engine, EngineConfig};
use crate::solo::Oracle;
use crate::store::Librarian;
use rand::rngs::StdRng;
use rand::SeedableRng;
use serenity::all::{Command, Context, EventHandler, Interaction, Message, Ready};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// How often idle tables are swept.
const SWEEP_EVERY: Duration = Duration::from_secs(5 * 60);

/// Discord event handler. The engine is built on the first `ready`, once the
/// client's HTTP handle exists.
pub struct HeadcaseHandler {
    librarian: Arc<Librarian>,
    oracle: Option<Arc<dyn Oracle>>,
    config: EngineConfig,
    engine: OnceLock<Arc<Engine>>,
    sweeping: AtomicBool,
}

impl std::fmt::Debug for HeadcaseHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HeadcaseHandler")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl HeadcaseHandler {
    pub fn new(
        librarian: Arc<Librarian>,
        oracle: Option<Arc<dyn Oracle>>,
        config: EngineConfig,
    ) -> Self {
        Self {
            librarian,
            oracle,
            config,
            engine: OnceLock::new(),
            sweeping: AtomicBool::new(false),
        }
    }

    fn engine(&self, ctx: &Context) -> &Arc<Engine> {
        self.engine.get_or_init(|| {
            Arc::new(Engine::new(
                Arc::clone(&self.librarian),
                Arc::new(DiscordOutbox::new(Arc::clone(&ctx.http))),
                self.oracle.clone(),
                StdRng::from_entropy(),
                self.config.clone(),
            ))
        })
    }
}

#[async_trait::async_trait]
impl EventHandler for HeadcaseHandler {
    async fn ready(&self, ctx: Context, ready: Ready) {
        tracing::info!(bot = "headcase", user = %ready.user.name, "Headcase connected");
        let engine = Arc::clone(self.engine(&ctx));
        for def in [super::play_definition(), super::admin_definition()] {
            if let Err(e) = Command::create_global_command(&ctx.http, def).await {
                tracing::error!(bot = "headcase", err = %e, "failed to register commands");
            }
        }
        // `ready` fires again on reconnect; start the sweeper once.
        if !self.sweeping.swap(true, Ordering::SeqCst) {
            tokio::spawn(async move {
                let mut tick = tokio::time::interval(SWEEP_EVERY);
                loop {
                    tick.tick().await;
                    let closed = engine.sweep().await;
                    if closed > 0 {
                        tracing::info!(bot = "headcase", closed, "closed idle tables");
                    }
                }
            });
        }
    }

    /// Solo games are played in DMs.
    #[tracing::instrument(skip(self, ctx, msg), fields(user = %msg.author.id))]
    async fn message(&self, ctx: Context, msg: Message) {
        let me = ctx.cache.current_user().id;
        if msg.author.bot
            || msg.author.id == me
            || msg.guild_id.is_some()
            || msg.content.trim().is_empty()
        {
            return;
        }
        let engine = Arc::clone(self.engine(&ctx));
        // LLM calls can be slow; don't hold up the gateway.
        tokio::spawn(async move {
            let _typing = msg.channel_id.start_typing(&ctx.http);
            let text = engine.solo_message(msg.author.id.get(), &msg.content).await;
            if let Err(e) = msg
                .channel_id
                .say(&ctx.http, super::render::fit(text))
                .await
            {
                tracing::error!(bot = "headcase", err = %e, "failed to answer DM");
            }
        });
    }

    async fn interaction_create(&self, ctx: Context, interaction: Interaction) {
        match interaction {
            Interaction::Command(c) => self.on_command(&ctx, &c).await,
            Interaction::Component(c) => self.on_component(&ctx, &c).await,
            Interaction::Modal(m) => self.on_modal(&ctx, &m).await,
            _ => {}
        }
    }
}
