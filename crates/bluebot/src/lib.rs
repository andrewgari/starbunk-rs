#![allow(clippy::double_must_use)]
mod classifier;
mod gate;
mod shadow;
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
    model: String,
    timeout: Duration,
    threshold: f32,
    gate: gate::GateState,
    classifier: Arc<dyn BlueClassifier>,
}

impl Classification {
    pub fn new(cfg: &LlmConfig, classifier: Arc<dyn BlueClassifier>) -> Self {
        Self {
            mode: cfg.mode,
            model: cfg.model.clone(),
            timeout: cfg.timeout,
            threshold: cfg.threshold,
            gate: gate::GateState::new(cfg.per_channel_per_min, cfg.max_inflight),
            classifier,
        }
    }

    /// Call only when `ReplyBot::handle` returned false. Returns the task handle if spawned.
    pub fn on_unhandled(
        &self,
        content: &str,
        channel_id: u64,
        message_id: u64,
    ) -> Option<tokio::task::JoinHandle<()>> {
        if self.mode == LlmMode::Off {
            return None;
        }
        let permit = match gate::should_classify(content, channel_id, Instant::now(), &self.gate) {
            Ok(p) => p,
            Err(reason) => {
                shadow::record_skipped(reason.as_str());
                return None;
            }
        };
        let text = gate::prompt_text(content);
        let classifier = self.classifier.clone();
        let timeout = self.timeout;
        let (mode, model, threshold) = (self.mode, self.model.clone(), self.threshold);
        let content = content.to_string();
        Some(tokio::spawn(async move {
            let _permit = permit;
            let start = Instant::now();
            let res = tokio::time::timeout(timeout, classifier.classify(&text)).await;
            let latency = start.elapsed();
            let (outcome, verdict) = match res {
                Ok(Ok(v)) => (shadow::Outcome::from_verdict(&v, threshold), Some(v)),
                Ok(Err(e)) => (shadow::Outcome::from_error(&e), None),
                Err(_) => (shadow::Outcome::Timeout, None),
            };
            // Shadow (and, until B4, live) only logs: no Discord call, no state change.
            shadow::emit(
                mode,
                &model,
                channel_id,
                message_id,
                &content,
                &shadow::Record {
                    outcome,
                    verdict,
                    latency,
                },
            );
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
        if cfg.mode != LlmMode::Off {
            let url = base_url.clone();
            tokio::spawn(async move { shadow::warn_if_ollama_unreachable(&url).await });
        }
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
                self.llm
                    .on_unhandled(&msg.content, msg.channel_id.get(), msg.id.get());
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
        assert!(c.on_unhandled("the sky is very blue today", 1, 9).is_none());
        assert_eq!(n.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn shadow_mode_classifies_gated_messages_only() {
        let n = Arc::new(AtomicUsize::new(0));
        let c = Classification::new(
            &cfg(&[("BLUEBOT_LLM_MODE", "shadow")]),
            Arc::new(Spy(n.clone())),
        );
        assert!(c.on_unhandled("too short", 1, 9).is_none());
        c.on_unhandled("the sky is very blue today", 1, 9)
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
        c.on_unhandled("the sky is very blue today", 1, 9)
            .unwrap()
            .await
            .unwrap();
        assert!(c.on_unhandled("the sky is very blue today", 2, 9).is_some());
    }

    #[derive(Clone, Default)]
    struct Buf(Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Buf {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Buf {
        type Writer = Buf;
        fn make_writer(&'a self) -> Buf {
            self.clone()
        }
    }

    struct Fixed(anyhow::Result<Verdict>, Arc<std::sync::Mutex<Vec<String>>>);
    #[async_trait]
    impl BlueClassifier for Fixed {
        async fn classify(&self, t: &str) -> anyhow::Result<Verdict> {
            self.1.lock().unwrap().push(t.to_string());
            match &self.0 {
                Ok(v) => Ok(*v),
                Err(e) => Err(anyhow::anyhow!("{e}")),
            }
        }
    }

    async fn run_shadow(c: Arc<dyn BlueClassifier>, text: &str, extra: &[(&str, &str)]) -> String {
        let buf = Buf::default();
        let sub = tracing_subscriber::fmt()
            .with_writer(buf.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::TRACE)
            .finish();
        let _g = tracing::subscriber::set_default(sub);
        let mut env = vec![("BLUEBOT_LLM_MODE", "shadow")];
        env.extend_from_slice(extra);
        let cl = Classification::new(&cfg(&env), c);
        cl.on_unhandled(text, 4242, 777).unwrap().await.unwrap();
        let out = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        out
    }

    #[tokio::test(flavor = "current_thread")]
    async fn shadow_confident_yes_logs_exactly_one_would_reply() {
        let v = Verdict {
            is_blue: true,
            kind: Kind::Color,
            confidence: 0.95,
        };
        let out = run_shadow(
            Arc::new(Fixed(Ok(v), Default::default())),
            "the sky is very blue today",
            &[],
        )
        .await;
        let lines: Vec<_> = out.lines().filter(|l| l.contains("llm_shadow")).collect();
        assert_eq!(lines.len(), 1, "{out}");
        for want in [
            "outcome=\"would_reply\"",
            "mode=\"shadow\"",
            "channel_id=4242",
            "message_id=777",
            "model=\"qwen3:8b\"",
            "bluebot::llm",
        ] {
            assert!(lines[0].contains(want), "missing {want}: {}", lines[0]);
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn shadow_outcomes_cover_negative_below_threshold_and_errors() {
        let blue = |c| Verdict {
            is_blue: true,
            kind: Kind::Color,
            confidence: c,
        };
        let t = "the sky is very blue today";
        let o = run_shadow(
            Arc::new(Fixed(Ok(Verdict::default()), Default::default())),
            t,
            &[],
        )
        .await;
        assert!(o.contains("outcome=\"negative\""), "{o}");
        let o = run_shadow(Arc::new(Fixed(Ok(blue(0.5)), Default::default())), t, &[]).await;
        assert!(o.contains("outcome=\"below_threshold\""), "{o}");
        let o = run_shadow(
            Arc::new(Fixed(Err(anyhow::anyhow!("boom")), Default::default())),
            t,
            &[],
        )
        .await;
        assert!(o.contains("outcome=\"llm_error\""), "{o}");
        struct Bad;
        #[async_trait]
        impl BlueClassifier for Bad {
            async fn classify(&self, _t: &str) -> anyhow::Result<Verdict> {
                classifier::parse_verdict("garbage")
            }
        }
        let o = run_shadow(Arc::new(Bad), t, &[]).await;
        assert!(o.contains("outcome=\"parse_error\""), "{o}");
        let o = run_shadow(Arc::new(Slow), t, &[("BLUEBOT_LLM_TIMEOUT_MS", "20")]).await;
        assert!(o.contains("outcome=\"timeout\""), "{o}");
        assert_eq!(o.matches("llm_shadow").count(), 1);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn privacy_mentions_stripped_and_no_author_in_event_or_prompt() {
        let seen: Arc<std::sync::Mutex<Vec<String>>> = Default::default();
        let out = run_shadow(
            Arc::new(Fixed(Ok(Verdict::default()), seen.clone())),
            "hey <@123456789> the sky is blue <@!987654321>",
            &[],
        )
        .await;
        assert!(!out.contains("123456789"), "{out}");
        assert!(!out.contains("987654321"), "{out}");
        assert!(!out.contains("<@"), "{out}");
        assert!(out.contains("hey the sky is blue"), "{out}");
        // Author identity is never an input to the classifier path.
        for p in seen.lock().unwrap().iter() {
            assert!(!p.to_lowercase().contains("author"));
        }
    }

    #[test]
    fn log_text_truncates_to_300() {
        assert_eq!(shadow::log_text(&"a".repeat(500)).chars().count(), 300);
    }
}
