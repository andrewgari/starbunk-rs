use crate::commands::{handle_ratmas_command, register_commands};
use crate::interaction::{handle_component_interaction, handle_modal_interaction};
use crate::ratmas::config::RatmasConfig;
use crate::ratmas::registry::RatmasStore;
use async_trait::async_trait;
use serenity::all::{Context, EventHandler, Interaction, Ready};
use std::sync::Arc;

#[derive(Debug)]
pub struct RatBotHandler {
    store: Arc<dyn RatmasStore>,
    cfg: Arc<RatmasConfig>,
}

impl std::fmt::Debug for dyn RatmasStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("dyn RatmasStore")
    }
}

impl RatBotHandler {
    pub fn new(store: Arc<dyn RatmasStore>, cfg: Arc<RatmasConfig>) -> Self {
        Self { store, cfg }
    }
}

#[async_trait]
impl EventHandler for RatBotHandler {
    async fn ready(&self, ctx: Context, ready: Ready) {
        tracing::info!(bot = "ratbot", user = %ready.user.name, "connected");
        if let Err(e) = register_commands(&ctx).await {
            tracing::error!(bot = "ratbot", err = %e, "failed to register commands");
        }
    }

    async fn interaction_create(&self, ctx: Context, interaction: Interaction) {
        let result = match interaction {
            Interaction::Command(c) if c.data.name == "ratmas" => {
                handle_ratmas_command(&ctx, &c, self.store.clone(), &self.cfg).await
            }
            Interaction::Component(c) => {
                handle_component_interaction(&ctx, &c, self.store.clone(), &self.cfg).await
            }
            Interaction::Modal(m) => handle_modal_interaction(&ctx, &m, self.store.clone()).await,
            _ => Ok(()),
        };
        if let Err(e) = result {
            tracing::error!(bot = "ratbot", err = %e, "interaction handling failed");
        }
    }
}
