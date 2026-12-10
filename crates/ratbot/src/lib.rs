#![allow(clippy::double_must_use)]
pub mod assignment;
pub mod bot;
pub mod commands;
pub mod interaction;
pub mod ratmas;
pub mod routing;

use std::path::Path;
use std::sync::Arc;

/// Default location of the Ratmas data file (override with `RATMAS_DATA_PATH`).
pub const DEFAULT_DATA_PATH: &str = "data/ratmas.json";

pub async fn run(data_path: &Path, config_path: &Path) -> anyhow::Result<()> {
    let cfg = ratmas::config::RatmasConfig::load_optional(config_path)?.map(Arc::new);
    if cfg.is_none() {
        tracing::warn!(bot = "ratbot", path = %config_path.display(), "ratmas config not found; running idle");
    }
    let store = Arc::new(ratmas::FileStore::open(data_path)?);
    let handler = bot::RatBotHandler::new(store, cfg);
    // Slash commands, buttons and modals need no privileged message intents;
    // member listing is REST (requires the Server Members intent enabled in the portal).
    let intents = serenity::all::GatewayIntents::GUILDS;
    starbunk::utils::run_bot("RatBot", intents, handler).await
}
