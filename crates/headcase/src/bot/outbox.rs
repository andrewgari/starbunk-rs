//! The engine's only way to talk to Discord, in Discord-free types.

/// Button colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Primary,
    Secondary,
    Success,
    Danger,
}

/// One button on a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    pub id: String,
    pub label: String,
    pub style: Style,
}

/// A message to post.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OutMsg {
    pub text: String,
    pub buttons: Vec<Button>,
    /// Users this message may ping. Everyone else's mention is silent.
    pub ping: Vec<u64>,
}

impl OutMsg {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
}

/// Discord side effects. `DiscordOutbox` is the serenity implementation;
/// tests use a recording fake.
#[async_trait::async_trait]
pub trait Outbox: Send + Sync {
    /// Post to a channel or thread. Returns the message id.
    async fn send(&self, channel: u64, msg: OutMsg) -> anyhow::Result<u64>;
    /// Replace a message's text and buttons.
    async fn edit(&self, channel: u64, message: u64, msg: OutMsg) -> anyhow::Result<()>;
    /// Open a private thread under `channel` that only invited members (and
    /// moderators) can see. Returns the thread id.
    async fn open_private_thread(&self, channel: u64, name: &str) -> anyhow::Result<u64>;
    /// Invite a user to a private thread.
    async fn add_to_thread(&self, thread: u64, user: u64) -> anyhow::Result<()>;
    /// Archive and lock a thread, or delete it.
    async fn close_thread(&self, thread: u64, delete: bool) -> anyhow::Result<()>;
    /// Send a direct message.
    async fn dm(&self, user: u64, text: &str) -> anyhow::Result<()>;
}
