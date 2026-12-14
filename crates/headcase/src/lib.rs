//! Headcase — a hidden-character guessing game for Discord.
//!
//! Everyone can see who you are, except you.
//!
//! * [`catalog`] — decks, characters, clues and bundles (pure data).
//! * [`store`] — persistence for the library (Postgres or in-memory).
//! * [`game`] — Discord-free rules: dealing, turns, guess matching, tables.
//! * [`solo`] — one-player games in DMs, answered by an LLM.
//! * [`bot`] — Discord wiring: slash commands, buttons, the spectator thread.

pub mod catalog;
pub mod game;
pub mod solo;
pub mod store;
