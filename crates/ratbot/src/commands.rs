//! Serenity glue: slash-command registration and `/ratmas` dispatch.

use crate::interaction::{fetch_role_members, DiscordDm};
use crate::ratmas::config::RatmasConfig;
use crate::ratmas::copy;
use crate::ratmas::interaction::{handle_assign_command, run_start, CommandReply};
use crate::ratmas::permission::may_run_admin_command;
use crate::ratmas::registry::RatmasStore;
use rand::SeedableRng;
use serenity::all::{
    ButtonStyle, ChannelId, Command, CommandInteraction, CommandOptionType, Context,
    CreateActionRow, CreateButton, CreateCommand, CreateCommandOption, CreateInteractionResponse,
    CreateInteractionResponseMessage, CreateMessage, EditInteractionResponse, Permissions, RoleId,
};
use std::sync::Arc;

pub async fn register_commands(ctx: &Context) -> anyhow::Result<()> {
    Command::create_global_command(
        ctx,
        CreateCommand::new("ratmas")
            .description("Run the Ratmas Secret Santa (Manage Server only)")
            .default_member_permissions(Permissions::MANAGE_GUILD)
            .dm_permission(false)
            .add_option(CreateCommandOption::new(
                CommandOptionType::SubCommand,
                "post",
                "Post the Ratmas sign-up message with the Join / Leave button",
            ))
            .add_option(CreateCommandOption::new(
                CommandOptionType::SubCommand,
                "start",
                "DM every @ratmas role holder a wishlist button",
            ))
            .add_option(CreateCommandOption::new(
                CommandOptionType::SubCommand,
                "assign",
                "Randomly assign Secret Santas and DM each giver",
            )),
    )
    .await?;
    Ok(())
}

#[tracing::instrument(skip(ctx, command, store, cfg), fields(user = %command.user.id))]
pub async fn handle_ratmas_command(
    ctx: &Context,
    command: &CommandInteraction,
    store: Arc<dyn RatmasStore>,
    cfg: &RatmasConfig,
) -> anyhow::Result<()> {
    // Always ephemeral: defer first, DM fan-out can exceed Discord's 3s window.
    command
        .create_response(
            &ctx.http,
            CreateInteractionResponse::Defer(
                CreateInteractionResponseMessage::new().ephemeral(true),
            ),
        )
        .await?;

    let reply = build_reply(ctx, command, store, cfg).await;
    command
        .edit_response(
            &ctx.http,
            EditInteractionResponse::new().content(reply.content),
        )
        .await?;
    Ok(())
}

async fn build_reply(
    ctx: &Context,
    command: &CommandInteraction,
    store: Arc<dyn RatmasStore>,
    cfg: &RatmasConfig,
) -> CommandReply {
    let denied = |msg: &str| CommandReply {
        content: msg.to_string(),
        ephemeral: true,
    };
    let (Some(member), Some(guild_id)) = (command.member.as_ref(), command.guild_id) else {
        return denied("Run this command in a server.");
    };
    if !crate::ratmas::permission::guild_allowed(cfg.guild_id, Some(guild_id.get())) {
        return denied(copy::NOT_SET_UP);
    }
    if !may_run_admin_command(member.permissions.unwrap_or_default()) {
        return denied("You need the Manage Server permission to use this command.");
    }
    let Some(sub) = command.data.options.first().map(|o| o.name.as_str()) else {
        return denied("Unknown subcommand.");
    };
    let year = cfg.year;
    if sub == "post" {
        return post_signup(ctx, cfg).await;
    }
    let members = match fetch_role_members(ctx, guild_id, RoleId::new(cfg.role_id)).await {
        Ok(m) => m,
        Err(e) => {
            tracing::error!(bot = "ratbot", year, err = %e, "failed to list role members");
            return denied(&format!("Could not list members of the @ratmas role: {e}"));
        }
    };
    let dm = DiscordDm::new(ctx.http.clone());
    match sub {
        "start" => run_start(year, &members, &dm).await,
        "assign" => {
            let mut rng = rand::rngs::StdRng::from_entropy();
            handle_assign_command(year, &members, store.as_ref(), &dm, &mut rng).await
        }
        _ => denied("Unknown subcommand."),
    }
}

/// `/ratmas post`: manual signup post with the single toggle button.
async fn post_signup(ctx: &Context, cfg: &RatmasConfig) -> CommandReply {
    let content = format!(
        "{}\n{}",
        copy::SIGNUP_LINE,
        copy::signup_count(
            crate::interaction::fetch_role_members(
                ctx,
                serenity::all::GuildId::new(cfg.guild_id),
                RoleId::new(cfg.role_id)
            )
            .await
            .map(|m| m.len())
            .unwrap_or(0)
        )
    );
    let button = CreateButton::new(crate::ratmas::toggle::custom_id(
        crate::ratmas::toggle::Intent::Toggle,
        cfg.year,
    ))
    .label(copy::BUTTON_TOGGLE)
    .style(ButtonStyle::Primary);
    let msg = CreateMessage::new()
        .content(content)
        .components(vec![CreateActionRow::Buttons(vec![button])]);
    match ChannelId::new(cfg.signup_channel_id)
        .send_message(&ctx.http, msg)
        .await
    {
        Ok(_) => CommandReply {
            content: format!(
                "Posted the sign-up message in <#{}>.",
                cfg.signup_channel_id
            ),
            ephemeral: true,
        },
        Err(e) => {
            tracing::error!(bot = "ratbot", err = %e, "failed to post signup message");
            CommandReply {
                content: format!("Could not post the sign-up message: {e}"),
                ephemeral: true,
            }
        }
    }
}
