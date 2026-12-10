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
        let cfg: Self = serde_yaml::from_str(text)?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Read, parse and validate the file at `path`.
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| anyhow::anyhow!("reading ratmas config {}: {e}", path.display()))?;
        Self::parse(&text)
    }

    /// Like `load`, but a missing file is `Ok(None)` (bot runs idle). A file
    /// that exists and is invalid is still an error.
    pub fn load_optional(path: &Path) -> anyhow::Result<Option<Self>> {
        if !path.exists() {
            return Ok(None);
        }
        Self::load(path).map(Some)
    }

    /// Reject zero ids and an empty timezone.
    pub fn validate(&self) -> anyhow::Result<()> {
        let required = [
            ("guild_id", self.guild_id),
            ("role_id", self.role_id),
            ("signup_channel_id", self.signup_channel_id),
            ("mod_channel_id", self.mod_channel_id),
        ];
        for (name, id) in required {
            if id == 0 {
                anyhow::bail!("ratmas config: {name} must be a non-zero id");
            }
        }
        if self.event_category_id == Some(0) {
            anyhow::bail!("ratmas config: event_category_id must be non-zero or null");
        }
        if self.timezone.trim().is_empty() {
            anyhow::bail!("ratmas config: timezone must not be empty");
        }
        Ok(())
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
    fn missing_file_is_idle_but_invalid_file_errors() {
        assert!(
            RatmasConfig::load_optional(Path::new("/nonexistent/ratmas.yml"))
                .expect("missing is ok")
                .is_none()
        );
        let dir = std::env::temp_dir().join(format!("ratmas-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("bad.yml");
        std::fs::write(&p, "year: 2026\n").unwrap();
        assert!(RatmasConfig::load_optional(&p).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn shipped_example_is_rejected_until_ids_are_filled() {
        let text = include_str!("../../../../config/ratmas.yml");
        assert!(RatmasConfig::parse(text).is_err(), "example has zero ids");
    }
}
