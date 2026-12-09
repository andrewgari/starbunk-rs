//! Serenity glue: Discord-backed DM senders, role-member lookup, and the
//! wishlist button/modal handlers.

use crate::ratmas::assign::{DmSender, Member};
use crate::ratmas::interaction::{
    handle_modal_submit, parse_wishlist_custom_id, PromptSender, WishlistPrompt,
};
use crate::ratmas::registry::RatmasStore;
use crate::ratmas::year::role_name;
use async_trait::async_trait;
use serenity::all::{
    ActionRowComponent, ButtonStyle, ComponentInteraction, Context, CreateActionRow, CreateButton,
    CreateInputText, CreateInteractionResponse, CreateInteractionResponseMessage, CreateMessage,
    CreateModal, GuildId, Http, InputTextStyle, ModalInteraction, UserId,
};
use std::sync::Arc;

/// Sends DMs (plain text and wishlist prompts) over the Discord HTTP API.
#[derive(Debug, Clone)]
pub struct DiscordDm {
    http: Arc<Http>,
}

impl DiscordDm {
    pub fn new(http: Arc<Http>) -> Self {
        Self { http }
    }

    async fn send(&self, user: UserId, msg: CreateMessage) -> Result<(), String> {
        let channel = user
            .create_dm_channel(&self.http)
            .await
            .map_err(|e| e.to_string())?;
        channel
            .id
            .send_message(&self.http, msg)
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

#[async_trait]
impl DmSender for DiscordDm {
    async fn send_dm(&self, user: UserId, text: &str) -> Result<(), String> {
        self.send(user, CreateMessage::new().content(text)).await
    }
}

#[async_trait]
impl PromptSender for DiscordDm {
    async fn send_prompt(&self, user: UserId, prompt: &WishlistPrompt) -> Result<(), String> {
        let button = CreateButton::new(prompt.button_custom_id.clone())
            .label("🎁 Submit my wishlist")
            .style(ButtonStyle::Primary);
        self.send(
            user,
            CreateMessage::new()
                .content(&prompt.text)
                .components(vec![CreateActionRow::Buttons(vec![button])]),
        )
        .await
    }
}

/// All non-bot guild members holding the `ratmas-<year>` role.
pub async fn fetch_role_members(
    ctx: &Context,
    guild_id: GuildId,
    year: i32,
) -> anyhow::Result<Vec<Member>> {
    let wanted = role_name(year);
    let roles = guild_id.roles(&ctx.http).await?;
    let Some(role_id) = roles
        .values()
        .find(|r| r.name.eq_ignore_ascii_case(&wanted))
        .map(|r| r.id)
    else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    let mut after: Option<UserId> = None;
    loop {
        let page = guild_id.members(&ctx.http, Some(1000), after).await?;
        let Some(last) = page.last().map(|m| m.user.id) else {
            break;
        };
        let full = page.len() == 1000;
        out.extend(
            page.into_iter()
                .filter(|m| !m.user.bot && m.roles.contains(&role_id))
                .map(|m| Member {
                    name: m.display_name().to_string(),
                    id: m.user.id,
                }),
        );
        if !full {
            break;
        }
        after = Some(last);
    }
    Ok(out)
}

/// Wishlist button pressed in a DM: open the modal.
#[tracing::instrument(skip(ctx, component), fields(user = %component.user.id))]
pub async fn handle_component_interaction(
    ctx: &Context,
    component: &ComponentInteraction,
) -> anyhow::Result<()> {
    let id = component.data.custom_id.as_str();
    if parse_wishlist_custom_id(id).is_none() {
        return Ok(());
    }
    let modal =
        CreateModal::new(id, "Ratmas wishlist").components(vec![CreateActionRow::InputText(
            CreateInputText::new(InputTextStyle::Short, "Amazon wishlist URL", "url")
                .placeholder("https://www.amazon.com/hz/wishlist/ls/...")
                .required(true),
        )]);
    component
        .create_response(&ctx.http, CreateInteractionResponse::Modal(modal))
        .await?;
    Ok(())
}

/// Wishlist modal submitted: save and confirm.
#[tracing::instrument(skip(ctx, modal, store), fields(user = %modal.user.id))]
pub async fn handle_modal_interaction(
    ctx: &Context,
    modal: &ModalInteraction,
    store: Arc<dyn RatmasStore>,
) -> anyhow::Result<()> {
    let Some(year) = parse_wishlist_custom_id(&modal.data.custom_id) else {
        return Ok(());
    };
    let url = modal
        .data
        .components
        .iter()
        .flat_map(|row| row.components.iter())
        .find_map(|c| match c {
            ActionRowComponent::InputText(t) if t.custom_id == "url" => t.value.clone(),
            _ => None,
        })
        .unwrap_or_default();
    let reply = match handle_modal_submit(year, modal.user.id, &url, store.as_ref()) {
        Ok(r) => r,
        Err(e) => {
            tracing::error!(bot = "ratbot", year, err = %e, "saving wishlist failed");
            crate::ratmas::interaction::CommandReply {
                content: "Something went wrong saving your wishlist; please try again.".into(),
                ephemeral: true,
            }
        }
    };
    modal
        .create_response(
            &ctx.http,
            CreateInteractionResponse::Message(
                CreateInteractionResponseMessage::new()
                    .content(reply.content)
                    .ephemeral(reply.ephemeral),
            ),
        )
        .await?;
    Ok(())
}
