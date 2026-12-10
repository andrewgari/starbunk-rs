//! Serenity glue: Discord-backed DM senders, role-member lookup, and the
//! wishlist button/modal handlers.

use crate::ratmas::assign::{DmSender, Member};
use crate::ratmas::config::RatmasConfig;
use crate::ratmas::copy;
use crate::ratmas::interaction::{
    handle_modal_submit, parse_wishlist_custom_id, PromptSender, WishlistPrompt,
};
use crate::ratmas::registry::RatmasStore;
use crate::ratmas::toggle::{self, Intent, Phase, RoleApi};
use async_trait::async_trait;
use serenity::all::{
    ActionRowComponent, ButtonStyle, ComponentInteraction, Context, CreateActionRow, CreateButton,
    CreateInputText, CreateInteractionResponse, CreateInteractionResponseMessage, CreateMessage,
    CreateModal, EditInteractionResponse, GuildId, Http, InputTextStyle, ModalInteraction, RoleId,
    UserId,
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

/// All non-bot guild members holding the permanent `@ratmas` role (`role_id`).
pub async fn fetch_role_members(
    ctx: &Context,
    guild_id: GuildId,
    role_id: RoleId,
) -> anyhow::Result<Vec<Member>> {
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

struct DiscordRoles<'a> {
    ctx: &'a Context,
    guild: GuildId,
    user: UserId,
    role: RoleId,
}

#[async_trait]
impl RoleApi for DiscordRoles<'_> {
    async fn add_role(&self) -> Result<(), String> {
        self.ctx
            .http
            .add_member_role(self.guild, self.user, self.role, Some("ratmas toggle"))
            .await
            .map_err(|e| e.to_string())
    }
    async fn remove_role(&self) -> Result<(), String> {
        self.ctx
            .http
            .remove_member_role(self.guild, self.user, self.role, Some("ratmas toggle"))
            .await
            .map_err(|e| e.to_string())
    }
    async fn diagnostics(&self) -> String {
        let me = self.ctx.cache.current_user().id;
        let roles = self.guild.roles(&self.ctx.http).await.ok();
        let Some(roles) = roles else {
            return "roles unavailable".into();
        };
        let Ok(member) = self.guild.member(&self.ctx.http, me).await else {
            return "bot member unavailable".into();
        };
        let top = member
            .roles
            .iter()
            .filter_map(|r| roles.get(r))
            .map(|r| r.position)
            .max();
        let target = roles.get(&self.role).map(|r| r.position);
        format!("bot_top_role_position={top:?} ratmas_role_position={target:?}")
    }
}

/// Toggle / leave / rejoin button pressed on the signup post or an ephemeral reply.
async fn handle_role_button(
    ctx: &Context,
    component: &ComponentInteraction,
    store: &dyn RatmasStore,
    cfg: &RatmasConfig,
    intent: Intent,
    year: i32,
) -> anyhow::Result<()> {
    component
        .create_response(
            &ctx.http,
            CreateInteractionResponse::Defer(
                CreateInteractionResponseMessage::new().ephemeral(true),
            ),
        )
        .await?;
    let (Some(member), Some(guild)) = (component.member.as_ref(), component.guild_id) else {
        component
            .edit_response(
                &ctx.http,
                EditInteractionResponse::new().content(copy::ROLE_FAILED),
            )
            .await?;
        return Ok(());
    };
    if !crate::ratmas::permission::guild_allowed(cfg.guild_id, Some(guild.get())) {
        component
            .edit_response(
                &ctx.http,
                EditInteractionResponse::new().content(copy::NOT_SET_UP),
            )
            .await?;
        return Ok(());
    }
    let role = RoleId::new(cfg.role_id);
    let has_role = member.roles.contains(&role);
    // R2 has no scheduler: the draw having happened is the only lockout signal.
    let phase = if store.has_assignments(year).unwrap_or(false) {
        Phase::Assigned
    } else {
        Phase::SignupOpen
    };
    let api = DiscordRoles {
        ctx,
        guild,
        user: component.user.id,
        role,
    };
    let reply = toggle::handle(intent, year, cfg.year, cfg.role_id, has_role, phase, &api).await;
    let mut edit = EditInteractionResponse::new().content(reply.content);
    if !reply.buttons.is_empty() {
        let buttons = reply
            .buttons
            .into_iter()
            .map(|b| {
                CreateButton::new(b.custom_id)
                    .label(b.label)
                    .style(ButtonStyle::Secondary)
            })
            .collect();
        edit = edit.components(vec![CreateActionRow::Buttons(buttons)]);
    }
    component.edit_response(&ctx.http, edit).await?;
    Ok(())
}

/// Wishlist button pressed in a DM: open the modal.
#[tracing::instrument(skip(ctx, component, store, cfg), fields(user = %component.user.id))]
pub async fn handle_component_interaction(
    ctx: &Context,
    component: &ComponentInteraction,
    store: Arc<dyn RatmasStore>,
    cfg: &RatmasConfig,
) -> anyhow::Result<()> {
    let id = component.data.custom_id.as_str();
    if let Some((intent, year)) = toggle::parse_custom_id(id) {
        return handle_role_button(ctx, component, store.as_ref(), cfg, intent, year).await;
    }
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
