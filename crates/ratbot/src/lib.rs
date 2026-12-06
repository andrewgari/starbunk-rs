#![allow(clippy::double_must_use)]
pub mod assignment;
pub mod bot;
pub mod commands;
pub mod interaction;
pub mod ratmas;
pub mod routing;
pub mod store;

use std::path::Path;
use std::sync::Arc;

/// Default location of the Ratmas data file (override with `RATMAS_DATA_PATH`).
pub const DEFAULT_DATA_PATH: &str = "data/ratmas.json";

pub async fn run(data_path: &Path) -> anyhow::Result<()> {
    let store = Arc::new(ratmas::FileStore::open(data_path)?);
    let handler = bot::RatBotHandler::new(store);
    // Slash commands, buttons and modals need no privileged message intents;
    // member listing is REST (requires the Server Members intent enabled in the portal).
    let intents = serenity::all::GatewayIntents::GUILDS;
    starbunk::utils::run_bot("RatBot", intents, handler).await
}
