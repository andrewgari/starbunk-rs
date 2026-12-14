//! Headcase — a hidden-character guessing game for Discord.
//!
//! Everyone at the table can see who you are except you. Each turn you ask
//! one yes/no question about yourself, then get one guess.
//!
//! * [`catalog`] — decks, characters, clues and bundles.
//! * [`game`] — the Discord-free table rules.
//! * [`solo`] — one-player games answered by an LLM.
//! * [`store`] — where the library lives (Postgres or memory).
//! * [`bot`] — Discord wiring.

pub mod bot;
pub mod catalog;
pub mod game;
pub mod solo;
pub mod store;

use std::sync::Arc;
use std::time::Duration;

fn env_flag(name: &str) -> bool {
    std::env::var(name)
        .is_ok_and(|v| matches!(v.trim().to_lowercase().as_str(), "1" | "true" | "yes"))
}

/// Engine settings from `HEADCASE_DELETE_THREADS` and `HEADCASE_IDLE_MINUTES`.
pub fn config_from_env() -> bot::EngineConfig {
    let mut config = bot::EngineConfig {
        delete_threads: env_flag("HEADCASE_DELETE_THREADS"),
        ..Default::default()
    };
    if let Some(mins) = std::env::var("HEADCASE_IDLE_MINUTES")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
    {
        config.idle = Duration::from_secs(mins.max(5) * 60);
    }
    config
}

/// The library store: Postgres when `DATABASE_URL` is set, else memory.
async fn store_from_env() -> anyhow::Result<Arc<dyn store::CatalogStore>> {
    let seed = !std::env::var("HEADCASE_SEED")
        .is_ok_and(|v| v.trim() == "0" || v.trim().eq_ignore_ascii_case("false"));
    match std::env::var("DATABASE_URL") {
        Ok(url) if !url.trim().is_empty() => {
            let pool = sqlx::postgres::PgPoolOptions::new()
                .max_connections(3)
                .connect(&url)
                .await?;
            Ok(Arc::new(store::PgCatalogStore::init(pool, seed).await?))
        }
        _ => {
            tracing::warn!(
                bot = "headcase",
                "DATABASE_URL unset; deck edits will be lost on restart"
            );
            Ok(Arc::new(
                store::MemoryStore::new(catalog::builtin_library()),
            ))
        }
    }
}

/// The solo-mode oracle, if an LLM provider is configured. Uses the tier in
/// `HEADCASE_LLM_TIER` (`high`, `medium` or `low`; default `medium`, since the
/// repo's default low tier is an embedding model).
fn oracle_from_env() -> Option<Arc<dyn solo::Oracle>> {
    let registry = match starbunk::llm::registry_from_env() {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(bot = "headcase", err = %e, "LLM setup failed; solo mode will be unavailable");
            return None;
        }
    };
    let tier = std::env::var("HEADCASE_LLM_TIER")
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let llm = match tier.as_str() {
        "high" => registry.high(),
        "low" => registry.low(),
        _ => registry.medium(),
    };
    if llm.is_none() {
        tracing::warn!(bot = "headcase", tier = %tier, "LLM tier not configured; solo mode will be unavailable");
    }
    llm.map(|l| Arc::new(solo::LlmOracle::new(l)) as Arc<dyn solo::Oracle>)
}

/// Load the library and start the Discord client.
pub async fn run() -> anyhow::Result<()> {
    let librarian = Arc::new(store::Librarian::load(store_from_env().await?).await?);
    let handler = bot::HeadcaseHandler::new(librarian, oracle_from_env(), config_from_env());
    let intents = starbunk::utils::default_intents()
        | serenity::all::GatewayIntents::GUILDS
        | serenity::all::GatewayIntents::DIRECT_MESSAGES;
    starbunk::utils::run_bot("Headcase", intents, handler).await
}
