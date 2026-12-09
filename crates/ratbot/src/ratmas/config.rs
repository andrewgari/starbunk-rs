//! `config/ratmas.yml` loader (ids only; schedule arrives in R3).

use serde::Deserialize;
use std::path::Path;

/// Default config location (override with `RATMAS_CONFIG_PATH`).
pub const DEFAULT_CONFIG_PATH: &str = "config/ratmas.yml";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RatmasConfig {
    pub year: i32,
    pub timezone: String,
    pub guild_id: u64,
    pub role_id: u64,
    pub signup_channel_id: u64,
    pub mod_channel_id: u64,
    #[serde(default)]
    pub event_category_id: Option<u64>,
}

impl RatmasConfig {
    /// Parse and validate YAML text.
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        todo!("parse {text}")
    }

    /// Read, parse and validate the file at `path`.
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        todo!("load {path:?}")
    }

    /// Reject zero ids and an empty timezone.
    pub fn validate(&self) -> anyhow::Result<()> {
        todo!("validate")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "year: 2026\ntimezone: America/New_York\nguild_id: 1\nrole_id: 2\nsignup_channel_id: 3\nmod_channel_id: 4\nevent_category_id: null\n";

    #[test]
    fn parses_valid_config() {
        let c = RatmasConfig::parse(GOOD).expect("valid");
        assert_eq!((c.year, c.guild_id, c.role_id), (2026, 1, 2));
        assert_eq!((c.signup_channel_id, c.mod_channel_id), (3, 4));
        assert_eq!(c.event_category_id, None);
    }

    #[test]
    fn ignores_future_schedule_keys() {
        let text = format!("{GOOD}schedule:\n  signup_post: 2026-11-01T12:00\nreminders: []\n");
        assert!(RatmasConfig::parse(&text).is_ok());
    }

    #[test]
    fn rejects_each_zero_id() {
        for field in ["guild_id", "role_id", "signup_channel_id", "mod_channel_id"] {
            let text = GOOD
                .lines()
                .map(|l| {
                    if l.starts_with(&format!("{field}:")) {
                        format!("{field}: 0")
                    } else {
                        l.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            let err = RatmasConfig::parse(&text).expect_err(field);
            assert!(err.to_string().contains(field), "{err}");
        }
    }

    #[test]
    fn rejects_zero_event_category_when_set() {
        let text = GOOD.replace("event_category_id: null", "event_category_id: 0");
        assert!(RatmasConfig::parse(&text).is_err());
    }

    #[test]
    fn rejects_missing_field_and_missing_file() {
        assert!(RatmasConfig::parse("year: 2026\n").is_err());
        assert!(RatmasConfig::load(Path::new("/nonexistent/ratmas.yml")).is_err());
    }

    #[test]
    fn shipped_example_is_rejected_until_ids_are_filled() {
        let text = include_str!("../../../../config/ratmas.yml");
        assert!(RatmasConfig::parse(text).is_err(), "example has zero ids");
    }
}
