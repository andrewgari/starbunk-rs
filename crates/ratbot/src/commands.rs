//! Serenity glue: slash-command registration and `/ratmas` dispatch.

use crate::interaction::{fetch_role_members, DiscordDm};
use crate::ratmas::interaction::{handle_assign_command, run_start, CommandReply};
use crate::ratmas::permission::may_run_admin_command;
use crate::ratmas::registry::RatmasStore;
use crate::ratmas::year::current_year;
use rand::SeedableRng;
use serenity::all::{
    Command, CommandInteraction, CommandOptionType, Context, CreateCommand, CreateCommandOption,
    CreateInteractionResponse, CreateInteractionResponseMessage, EditInteractionResponse,
    Permissions,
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
                "start",
                "DM every ratmas-<year> role holder a wishlist button",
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

#[tracing::instrument(skip(ctx, command, store), fields(user = %command.user.id))]
pub async fn handle_ratmas_command(
    ctx: &Context,
    command: &CommandInteraction,
    store: Arc<dyn RatmasStore>,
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

    let reply = build_reply(ctx, command, store).await;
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
) -> CommandReply {
    let denied = |msg: &str| CommandReply {
        content: msg.to_string(),
        ephemeral: true,
    };
    let (Some(member), Some(guild_id)) = (command.member.as_ref(), command.guild_id) else {
        return denied("Run this command in a server.");
    };
    if !may_run_admin_command(member.permissions.unwrap_or_default()) {
        return denied("You need the Manage Server permission to use this command.");
    }
    let Some(sub) = command.data.options.first().map(|o| o.name.as_str()) else {
        return denied("Unknown subcommand.");
    };
    let year = current_year();
    let members = match fetch_role_members(ctx, guild_id, year).await {
        Ok(m) => m,
        Err(e) => {
            tracing::error!(bot = "ratbot", year, err = %e, "failed to list role members");
            return denied(&format!(
                "Could not list members of the `ratmas-{year}` role: {e}"
            ));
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
