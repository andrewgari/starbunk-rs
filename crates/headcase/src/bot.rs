//! Discord wiring for Headcase.
//!
//! * [`Engine`] — Discord-free orchestration over [`crate::game`] and
//!   [`crate::solo`], talking to Discord only through [`Outbox`].
//! * [`HeadcaseHandler`] — the serenity `EventHandler`: slash commands,
//!   buttons, the words modal and solo DMs.
//! * [`DiscordOutbox`] — the serenity [`Outbox`]: channel posts, the private
//!   spectator thread and DMs.
//!
//! # Commands
//!
//! | Command | Who | Effect |
//! |---|---|---|
//! | `/headcase new [decks]` | anyone | open a table (bundle or deck name; default every deck) |
//! | Join / Leave / Start / Spectate buttons, or `/headcase join` etc. | | lobby |
//! | `/headcase peek` | anyone | ephemeral: players see everyone else's character, others see all |
//! | `/headcase spectate` | non-players | join the private spectator thread |
//! | `/headcase ask <question>` | player on turn | posts the question with answer buttons |
//! | `/headcase guess <name>` / `pass` | player on turn | ends the turn |
//! | `/headcase hint` | player on turn, assist mode | posts another true clue |
//! | `/headcase giveup` | player | stop guessing |
//! | `/headcase end` | host or Manage Server | end the table |
//! | `/headcase solo [decks]` | anyone | one-player game in DMs, answered by the LLM |
//! | `/headcase decks`, `/headcase help` | anyone | ephemeral info |
//! | `/headcase-admin …` | Manage Server | edit decks, characters, clues, bundles; import/export JSON |

pub mod admin;
pub mod commands;
mod discord_outbox;
pub mod engine;
mod handler;
pub mod ids;
pub mod outbox;
pub mod render;

pub use commands::{admin_definition, play_definition, AdminCommand, PlayCommand};
pub use discord_outbox::DiscordOutbox;
pub use engine::{Engine, EngineConfig, Reply};
pub use handler::HeadcaseHandler;
pub use outbox::{Button, OutMsg, Outbox, Style};
