//! Slash command dispatch.

use super::reply::{display_name, edit, is_admin};
use super::HeadcaseHandler;
use crate::bot::admin::{self, AdminReply, MAX_IMPORT_BYTES};
use crate::bot::commands::{subcommand, AdminCommand, PlayCommand, ADMIN, PLAY};
use crate::bot::render;
use serenity::all::{CommandInteraction, Context, CreateAttachment, EditInteractionResponse};

impl HeadcaseHandler {
    #[tracing::instrument(skip(self, ctx, command), fields(channel = %command.channel_id, cmd = %command.data.name))]
    pub(super) async fn on_command(&self, ctx: &Context, command: &CommandInteraction) {
        let Some((sub, opts)) = subcommand(&command.data.options) else {
            return;
        };
        // Everything answers privately; posts to the channel go through the
        // outbox. Defer first so slow work never misses the 3-second window.
        if let Err(e) = command.defer_ephemeral(&ctx.http).await {
            tracing::error!(bot = "headcase", err = %e, "failed to defer command");
            return;
        }
        let response = match command.data.name.as_str() {
            PLAY => match PlayCommand::parse(sub, &opts) {
                Some(cmd) => edit(self.play(ctx, command, cmd).await),
                None => return,
            },
            ADMIN => match AdminCommand::parse(sub, &opts) {
                Some(cmd) => self.admin(command, cmd).await,
                None => return,
            },
            _ => return,
        };
        if let Err(e) = command.edit_response(&ctx.http, response).await {
            tracing::error!(bot = "headcase", err = %e, "failed to answer command");
        }
    }

    async fn play(&self, ctx: &Context, command: &CommandInteraction, cmd: PlayCommand) -> String {
        let engine = self.engine(ctx);
        let (channel, user) = (command.channel_id.get(), command.user.id.get());
        let name = || display_name(&command.user, command.member.as_deref());
        match cmd {
            PlayCommand::New { pool } => engine.new_lobby(channel, user, &name(), pool).await,
            PlayCommand::Join => engine.join(channel, user, &name()).await,
            PlayCommand::Leave => engine.leave(channel, user).await,
            PlayCommand::Start => engine.start(channel, user).await,
            PlayCommand::Peek => engine.peek(channel, user),
            PlayCommand::Spectate => engine.spectate(channel, user).await,
            PlayCommand::Ask(q) => engine.ask(channel, user, &q).await,
            PlayCommand::Guess(g) => engine.guess(channel, user, &g).await,
            PlayCommand::Pass => engine.pass(channel, user).await,
            PlayCommand::Hint => engine.hint(channel, user).await,
            PlayCommand::GiveUp => engine.give_up(channel, user).await,
            PlayCommand::End => engine.end(channel, user, is_admin(command)).await,
            PlayCommand::Solo { pool } => engine.solo_start(user, pool).await,
            PlayCommand::Decks => render::library_list(&self.librarian.snapshot().await),
            PlayCommand::Help => render::help(),
        }
    }

    async fn admin(
        &self,
        command: &CommandInteraction,
        cmd: AdminCommand,
    ) -> EditInteractionResponse {
        // Discord hides the command from non-admins by default, but server
        // owners can change that, so check again.
        if !is_admin(command) {
            return edit("Only members with Manage Server can edit Headcase decks.".into());
        }
        let import = if cmd == AdminCommand::Import {
            read_attachment(command).await
        } else {
            None
        };
        tracing::info!(bot = "headcase", admin = %command.user.id, ?cmd, "admin edit");
        match admin::run(&self.librarian, cmd, import).await {
            AdminReply::Text(t) => edit(t),
            AdminReply::File { name, body } => edit("Here's the whole library.".into())
                .new_attachment(CreateAttachment::bytes(body.into_bytes(), name)),
        }
    }
}

/// The uploaded import file as text, if it's small enough and UTF-8.
async fn read_attachment(command: &CommandInteraction) -> Option<String> {
    let file = command.data.resolved.attachments.values().next()?;
    if file.size > MAX_IMPORT_BYTES {
        return None;
    }
    match file.download().await {
        Ok(bytes) => String::from_utf8(bytes).ok(),
        Err(e) => {
            tracing::warn!(bot = "headcase", err = %e, "could not download import file");
            None
        }
    }
}
