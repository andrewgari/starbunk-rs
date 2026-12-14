//! Discord-free game rules for Headcase.
//!
//! * [`deal`] — hand out hidden characters from a pool of decks.
//! * [`matching`] — does a typed guess name the hidden character?
//! * [`Game`] — one table's turn loop: ask, answer, guess, pass, hint, give up.
//! * [`Lobby`] / [`Tables`] — who is sitting where, keyed by channel.
//!
//! Ids are plain `u64` snowflakes so the whole loop is unit-testable.
//!
//! # Rules
//!
//! Each player is dealt a hidden character and one opening clue. On your turn
//! you ask one yes/no question about your own character (anyone else at the
//! table answers), then make one guess or pass. A wrong guess or a pass ends
//! your turn. Once one player gets theirs, everyone still playing switches to
//! **assist mode**: open questions and worded answers are fine, and the player
//! on turn can ask the bot for a hint. The game ends when nobody is left
//! guessing.

mod answer;
mod deal;
mod error;
mod event;
mod lobby;
pub mod matching;
mod player;
mod state;
mod tables;
mod turn;

pub use answer::Answer;
pub use deal::{deal, Hand};
pub use error::GameError;
pub use event::{FinalRow, GameEvent};
pub use lobby::{Lobby, MAX_PLAYERS};
pub use player::{LogEntry, Player};
pub use state::{Game, Viewer};
pub use tables::{Table, Tables};

/// Discord user id.
pub type UserId = u64;
/// Discord channel id.
pub type ChannelId = u64;
