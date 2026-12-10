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
    cfg: Option<Arc<RatmasConfig>>,
    /// One lock per event: toggle clicks and `/ratmas assign` serialize on it.
    event_lock: Arc<tokio::sync::Mutex<()>>,
}

impl std::fmt::Debug for dyn RatmasStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("dyn RatmasStore")
    }
}

impl RatBotHandler {
    pub fn new(store: Arc<dyn RatmasStore>, cfg: Option<Arc<RatmasConfig>>) -> Self {
        Self {
            store,
            cfg,
            event_lock: Arc::new(tokio::sync::Mutex::new(())),
        }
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
                let Some(cfg) = self.cfg.as_deref() else {
                    reply_not_set_up_command(&ctx, &c).await;
                    return;
                };
                let is_assign = c.data.options.first().is_some_and(|o| o.name == "assign");
                let _guard = if is_assign {
                    Some(self.event_lock.lock().await)
                } else {
                    None
                };
                handle_ratmas_command(&ctx, &c, self.store.clone(), cfg).await
            }
            Interaction::Component(c) => {
                let Some(cfg) = self.cfg.as_deref() else {
                    reply_not_set_up_component(&ctx, &c).await;
                    return;
                };
                let is_role_button =
                    crate::ratmas::toggle::parse_custom_id(&c.data.custom_id).is_some();
                let _guard = if is_role_button {
                    Some(self.event_lock.lock().await)
                } else {
                    None
                };
                handle_component_interaction(&ctx, &c, self.store.clone(), cfg).await
            }
            Interaction::Modal(m) => handle_modal_interaction(&ctx, &m, self.store.clone()).await,
            _ => Ok(()),
        };
        if let Err(e) = result {
            tracing::error!(bot = "ratbot", err = %e, "interaction handling failed");
        }
    }
}

async fn reply_not_set_up_command(ctx: &Context, c: &serenity::all::CommandInteraction) {
    use serenity::all::{CreateInteractionResponse, CreateInteractionResponseMessage};
    let msg = CreateInteractionResponseMessage::new()
        .content(crate::ratmas::copy::NOT_SET_UP)
        .ephemeral(true);
    if let Err(e) = c
        .create_response(&ctx.http, CreateInteractionResponse::Message(msg))
        .await
    {
        tracing::error!(bot = "ratbot", err = %e, "not-set-up reply failed");
    }
}

async fn reply_not_set_up_component(ctx: &Context, c: &serenity::all::ComponentInteraction) {
    use serenity::all::{CreateInteractionResponse, CreateInteractionResponseMessage};
    let msg = CreateInteractionResponseMessage::new()
        .content(crate::ratmas::copy::NOT_SET_UP)
        .ephemeral(true);
    if let Err(e) = c
        .create_response(&ctx.http, CreateInteractionResponse::Message(msg))
        .await
    {
        tracing::error!(bot = "ratbot", err = %e, "not-set-up reply failed");
    }
}
