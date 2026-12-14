//! serenity implementation of [`Outbox`].

use super::outbox::{Button, OutMsg, Outbox, Style};
use serenity::all::{
    AutoArchiveDuration, ButtonStyle, ChannelId, ChannelType, CreateActionRow,
    CreateAllowedMentions, CreateButton, CreateMessage, CreateThread, EditMessage, EditThread,
    Http, MessageId, UserId,
};
use std::sync::Arc;

/// Talks to Discord over the REST API.
#[derive(Debug, Clone)]
pub struct DiscordOutbox {
    http: Arc<Http>,
}

impl DiscordOutbox {
    pub fn new(http: Arc<Http>) -> Self {
        Self { http }
    }
}

fn style(s: Style) -> ButtonStyle {
    match s {
        Style::Primary => ButtonStyle::Primary,
        Style::Secondary => ButtonStyle::Secondary,
        Style::Success => ButtonStyle::Success,
        Style::Danger => ButtonStyle::Danger,
    }
}

/// Buttons in rows of five (Discord's limit).
pub(crate) fn rows(buttons: &[Button]) -> Vec<CreateActionRow> {
    buttons
        .chunks(5)
        .map(|chunk| {
            CreateActionRow::Buttons(
                chunk
                    .iter()
                    .map(|b| {
                        CreateButton::new(&b.id)
                            .label(&b.label)
                            .style(style(b.style))
                    })
                    .collect(),
            )
        })
        .collect()
}

/// Only the listed users may be pinged; nobody else, no roles, no @everyone.
fn mentions(ping: &[u64]) -> CreateAllowedMentions {
    CreateAllowedMentions::new().users(ping.iter().map(|u| UserId::new(*u)))
}

#[async_trait::async_trait]
impl Outbox for DiscordOutbox {
    async fn send(&self, channel: u64, msg: OutMsg) -> anyhow::Result<u64> {
        let out = CreateMessage::new()
            .content(msg.text)
            .components(rows(&msg.buttons))
            .allowed_mentions(mentions(&msg.ping));
        Ok(ChannelId::new(channel)
            .send_message(&self.http, out)
            .await?
            .id
            .get())
    }

    async fn edit(&self, channel: u64, message: u64, msg: OutMsg) -> anyhow::Result<()> {
        let out = EditMessage::new()
            .content(msg.text)
            .components(rows(&msg.buttons))
            .allowed_mentions(mentions(&msg.ping));
        ChannelId::new(channel)
            .edit_message(&self.http, MessageId::new(message), out)
            .await?;
        Ok(())
    }

    async fn open_private_thread(&self, channel: u64, name: &str) -> anyhow::Result<u64> {
        let thread = CreateThread::new(name)
            .kind(ChannelType::PrivateThread)
            .invitable(false)
            .auto_archive_duration(AutoArchiveDuration::OneDay);
        Ok(ChannelId::new(channel)
            .create_thread(&self.http, thread)
            .await?
            .id
            .get())
    }

    async fn add_to_thread(&self, thread: u64, user: u64) -> anyhow::Result<()> {
        ChannelId::new(thread)
            .add_thread_member(&self.http, UserId::new(user))
            .await?;
        Ok(())
    }

    async fn close_thread(&self, thread: u64, delete: bool) -> anyhow::Result<()> {
        let id = ChannelId::new(thread);
        if delete {
            id.delete(&self.http).await?;
        } else {
            id.edit_thread(&self.http, EditThread::new().archived(true).locked(true))
                .await?;
        }
        Ok(())
    }

    async fn dm(&self, user: u64, text: &str) -> anyhow::Result<()> {
        let channel = UserId::new(user).create_dm_channel(&self.http).await?;
        let out = CreateMessage::new()
            .content(text)
            .allowed_mentions(CreateAllowedMentions::new());
        channel.send_message(&self.http, out).await?;
        Ok(())
    }
}
