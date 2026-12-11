#![allow(clippy::double_must_use)]
mod classifier;
mod gate;
mod strategy;

pub use classifier::{BlueClassifier, Kind, OllamaBlueClassifier, Verdict};

use async_trait::async_trait;
use serenity::all::{Context, EventHandler, Message, Ready};
use starbunk::discord::{DiscordMessageService, WebhookService};
use starbunk::middleware::{all_of, GUILD_ONLY, HAS_CONTENT, NOT_BOT, NOT_SELF};
use starbunk::replybot::ReplyBot;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::OnceCell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LlmMode {
    #[default]
    Off,
    Shadow,
    Live,
}

impl LlmMode {
    /// Invalid values fall back to `Off` with a WARN.
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            None | Some("") | Some("off") => Self::Off,
            Some("shadow") => Self::Shadow,
            Some("live") => Self::Live,
            Some(other) => {
                tracing::warn!(value = other, "invalid BLUEBOT_LLM_MODE, using off");
                Self::Off
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct LlmConfig {
    pub mode: LlmMode,
    pub model: String,
    pub timeout: Duration,
    pub threshold: f32,
    pub per_channel_per_min: usize,
    pub max_inflight: usize,
    pub cooldown: Duration,
}

impl LlmConfig {
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Self {
        fn num<T: std::str::FromStr>(v: Option<String>, d: T) -> T {
            v.and_then(|s| s.trim().parse().ok()).unwrap_or(d)
        }
        Self {
            mode: LlmMode::parse(get("BLUEBOT_LLM_MODE").as_deref()),
            model: get("BLUEBOT_LLM_MODEL")
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "qwen3:8b".into()),
            timeout: Duration::from_millis(num(get("BLUEBOT_LLM_TIMEOUT_MS"), 1500)),
            threshold: num(get("BLUEBOT_LLM_THRESHOLD"), 0.8),
            per_channel_per_min: num(get("BLUEBOT_LLM_PER_CHANNEL_PER_MIN"), 6),
            max_inflight: num(get("BLUEBOT_LLM_MAX_INFLIGHT"), 2),
            cooldown: Duration::from_millis(num(get("BLUEBOT_LLM_COOLDOWN_MS"), 60_000)),
        }
    }

    pub fn from_env() -> Self {
        Self::from_lookup(|k| std::env::var(k).ok())
    }
}

/// Decides whether to classify a message no strategy handled, and runs the
/// classification in a background task. B1: results are only debug-logged;
/// it never sends anything and never touches shared state.
pub struct Classification {
    mode: LlmMode,
    timeout: Duration,
    gate: gate::GateState,
    classifier: Arc<dyn BlueClassifier>,
}

impl Classification {
    pub fn new(cfg: &LlmConfig, classifier: Arc<dyn BlueClassifier>) -> Self {
        Self {
            mode: cfg.mode,
            timeout: cfg.timeout,
            gate: gate::GateState::new(cfg.per_channel_per_min, cfg.max_inflight),
            classifier,
        }
    }

    /// Call only when `ReplyBot::handle` returned false. Returns the task handle if spawned.
    pub fn on_unhandled(
        &self,
        content: &str,
        channel_id: u64,
    ) -> Option<tokio::task::JoinHandle<()>> {
        if self.mode == LlmMode::Off {
            return None;
        }
        let permit = match gate::should_classify(content, channel_id, Instant::now(), &self.gate) {
            Ok(p) => p,
            Err(reason) => {
                tracing::trace!(reason = reason.as_str(), "bluebot llm skipped");
                return None;
            }
        };
        let text = gate::prompt_text(content);
        let classifier = self.classifier.clone();
        let timeout = self.timeout;
        Some(tokio::spawn(async move {
            let _permit = permit;
            match tokio::time::timeout(timeout, classifier.classify(&text)).await {
                Ok(Ok(v)) => tracing::debug!(
                    is_blue = v.is_blue,
                    confidence = v.confidence,
                    "bluebot llm verdict"
                ),
                Ok(Err(e)) => tracing::debug!(err = %e, "bluebot llm error"),
                Err(_) => tracing::debug!("bluebot llm timeout"),
            }
        }))
    }
}

struct Handler {
    filter: Arc<dyn starbunk::middleware::MessageFilter>,
    bot: OnceCell<ReplyBot>,
    llm: Classification,
    webhooks: OnceCell<Arc<WebhookService>>,
}

impl Handler {
    fn new() -> Self {
        let cfg = LlmConfig::from_env();
        let base_url = std::env::var("OLLAMA_BASE_URL")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "http://192.168.50.2:11434".to_string());
        let llm = Classification::new(
            &cfg,
            Arc::new(OllamaBlueClassifier::new(
                Arc::new(starbunk::llm::client::OllamaClient::new(
                    Some(base_url),
                    cfg.model.clone(),
                )),
                cfg.model.clone(),
            )),
        );
        Self {
            filter: all_of(vec![
                NOT_SELF.clone(),
                NOT_BOT.clone(),
                GUILD_ONLY.clone(),
                HAS_CONTENT.clone(),
            ]),
            bot: OnceCell::new(),
            llm,
            webhooks: OnceCell::new(),
        }
    }
}

#[async_trait]
impl EventHandler for Handler {
    async fn ready(&self, ctx: Context, ready: Ready) {
        tracing::info!("BlueBot connected as {}", ready.user.name);

        let ws = Arc::new(WebhookService::new(ctx.http.clone()));
        let _ = self.webhooks.set(ws.clone());

        let _ = self
            .bot
            .get_or_init(|| async {
                let state = strategy::state::SharedState::new();
                ReplyBot::new(
                    Arc::new(DiscordMessageService::new(ctx.http.clone(), ws)),
                    vec![
                        Box::new(strategy::RequestEnemyStrategy::new()),
                        Box::new(strategy::RequestConfirmStrategy::new()),
                        Box::new(strategy::ConfirmEnemyStrategy::new(state.clone())),
                        Box::new(strategy::ReplyConfirmStrategy::new(state.clone())),
                        Box::new(strategy::BlueStrategy::new(state.clone())),
                    ],
                )
            })
            .await;
    }

    async fn message(&self, ctx: Context, msg: Message) {
        let msg = starbunk::discord::StarbunkMessage::from_serenity(msg);
        if !self.filter.check(&ctx, &msg) {
            return;
        }
        if let Some(bot) = self.bot.get() {
            if !bot.handle(&ctx, &msg).await {
                self.llm.on_unhandled(&msg.content, msg.channel_id.get());
            }
        }
    }
}

pub async fn run() -> anyhow::Result<()> {
    starbunk::utils::run_bot(
        "BlueBot",
        starbunk::utils::default_intents(),
        Handler::new(),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Spy(Arc<AtomicUsize>);
    #[async_trait]
    impl BlueClassifier for Spy {
        async fn classify(&self, _t: &str) -> anyhow::Result<Verdict> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(Verdict::default())
        }
    }

    fn cfg(env: &[(&str, &str)]) -> LlmConfig {
        let m: HashMap<String, String> = env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        LlmConfig::from_lookup(|k| m.get(k).cloned())
    }

    #[test]
    fn env_defaults_per_spec() {
        let c = cfg(&[]);
        assert_eq!(c.mode, LlmMode::Off);
        assert_eq!(c.model, "qwen3:8b");
        assert_eq!(c.timeout, Duration::from_millis(1500));
        assert_eq!(c.threshold, 0.8);
        assert_eq!(c.per_channel_per_min, 6);
        assert_eq!(c.max_inflight, 2);
        assert_eq!(c.cooldown, Duration::from_millis(60_000));
    }

    #[test]
    fn mode_parsing_invalid_falls_back_to_off() {
        assert_eq!(cfg(&[("BLUEBOT_LLM_MODE", "shadow")]).mode, LlmMode::Shadow);
        assert_eq!(cfg(&[("BLUEBOT_LLM_MODE", "LIVE")]).mode, LlmMode::Live);
        assert_eq!(cfg(&[("BLUEBOT_LLM_MODE", "bogus")]).mode, LlmMode::Off);
    }

    #[tokio::test]
    async fn mode_off_never_calls_classifier() {
        let n = Arc::new(AtomicUsize::new(0));
        let c = Classification::new(&cfg(&[]), Arc::new(Spy(n.clone())));
        assert!(c.on_unhandled("the sky is very blue today", 1).is_none());
        assert_eq!(n.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn shadow_mode_classifies_gated_messages_only() {
        let n = Arc::new(AtomicUsize::new(0));
        let c = Classification::new(
            &cfg(&[("BLUEBOT_LLM_MODE", "shadow")]),
            Arc::new(Spy(n.clone())),
        );
        assert!(c.on_unhandled("too short", 1).is_none());
        c.on_unhandled("the sky is very blue today", 1)
            .unwrap()
            .await
            .unwrap();
        assert_eq!(n.load(Ordering::SeqCst), 1);
    }

    struct Slow;
    #[async_trait]
    impl BlueClassifier for Slow {
        async fn classify(&self, _t: &str) -> anyhow::Result<Verdict> {
            tokio::time::sleep(Duration::from_secs(30)).await;
            Ok(Verdict::default())
        }
    }

    #[tokio::test]
    async fn timeout_ends_task_and_releases_permit() {
        let c = Classification::new(
            &cfg(&[
                ("BLUEBOT_LLM_MODE", "shadow"),
                ("BLUEBOT_LLM_MAX_INFLIGHT", "1"),
                ("BLUEBOT_LLM_TIMEOUT_MS", "20"),
            ]),
            Arc::new(Slow),
        );
        c.on_unhandled("the sky is very blue today", 1)
            .unwrap()
            .await
            .unwrap();
        assert!(c.on_unhandled("the sky is very blue today", 2).is_some());
    }
}
