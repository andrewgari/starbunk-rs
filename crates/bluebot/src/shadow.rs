//! Shadow logging for the LLM classifier: exactly one structured event per
//! classified message (target `bluebot::llm`) plus OTEL metrics. Never carries
//! author identity; never sends anything.

use crate::classifier::{Kind, ParseError, Verdict};
use crate::LlmMode;
use regex::Regex;
use std::sync::{LazyLock, OnceLock};
use std::time::Duration;

const MAX_TEXT_CHARS: usize = 300;

static MENTIONS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<@[!&]?\d+>").expect("mention regex"));

/// Message text for the log: user/role mentions removed, truncated to 300 chars.
pub fn log_text(content: &str) -> String {
    let s = MENTIONS.replace_all(content, "");
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_TEXT_CHARS)
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Negative,
    BelowThreshold,
    WouldReply,
    Timeout,
    LlmError,
    ParseError,
}

impl Outcome {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Negative => "negative",
            Self::BelowThreshold => "below_threshold",
            Self::WouldReply => "would_reply",
            Self::Timeout => "timeout",
            Self::LlmError => "llm_error",
            Self::ParseError => "parse_error",
        }
    }

    pub fn from_verdict(v: &Verdict, threshold: f32) -> Self {
        if !v.counts_as_blue() {
            Self::Negative
        } else if v.confidence < threshold {
            Self::BelowThreshold
        } else {
            Self::WouldReply
        }
    }

    pub fn from_error(e: &anyhow::Error) -> Self {
        if e.downcast_ref::<ParseError>().is_some() {
            Self::ParseError
        } else {
            Self::LlmError
        }
    }
}

/// Result of one classify attempt, ready to log.
#[derive(Debug, Clone)]
pub struct Record {
    pub outcome: Outcome,
    pub verdict: Option<Verdict>,
    pub latency: Duration,
}

fn kind_str(k: Kind) -> &'static str {
    match k {
        Kind::Color => "color",
        Kind::Job => "job",
        Kind::Other => "other",
        Kind::None => "none",
    }
}

pub fn emit(
    mode: LlmMode,
    model: &str,
    channel_id: u64,
    message_id: u64,
    content: &str,
    rec: &Record,
) {
    let text = log_text(content);
    let verdict_json = rec
        .verdict
        .as_ref()
        .and_then(|v| serde_json::to_string(v).ok())
        .unwrap_or_default();
    tracing::info!(
        target: "bluebot::llm",
        llm_shadow = true,
        mode = if mode == LlmMode::Live { "live" } else { "shadow" },
        channel_id = channel_id,
        message_id = message_id,
        text = %text,
        verdict = %verdict_json,
        is_blue = rec.verdict.map(|v| v.is_blue),
        kind = rec.verdict.map(|v| kind_str(v.kind)),
        confidence = rec.verdict.map(|v| v.confidence as f64),
        outcome = rec.outcome.as_str(),
        latency_ms = rec.latency.as_millis() as u64,
        model = model,
        "llm shadow"
    );
    record_outcome(rec);
}

fn meter() -> opentelemetry::metrics::Meter {
    opentelemetry::global::meter("bluebot")
}

fn record_outcome(rec: &Record) {
    static OUTCOME: OnceLock<opentelemetry::metrics::Counter<u64>> = OnceLock::new();
    static LATENCY: OnceLock<opentelemetry::metrics::Histogram<u64>> = OnceLock::new();
    OUTCOME
        .get_or_init(|| meter().u64_counter("bluebot.llm.outcome").build())
        .add(
            1,
            &[opentelemetry::KeyValue::new(
                "outcome",
                rec.outcome.as_str(),
            )],
        );
    LATENCY
        .get_or_init(|| {
            meter()
                .u64_histogram("bluebot.llm.latency_ms")
                .with_unit("ms")
                .build()
        })
        .record(rec.latency.as_millis() as u64, &[]);
}

pub fn record_skipped(reason: &'static str) {
    static SKIPPED: OnceLock<opentelemetry::metrics::Counter<u64>> = OnceLock::new();
    SKIPPED
        .get_or_init(|| meter().u64_counter("bluebot.llm.skipped").build())
        .add(1, &[opentelemetry::KeyValue::new("reason", reason)]);
}

/// Startup probe: WARN once if Ollama is unreachable. Never blocks startup.
pub async fn warn_if_ollama_unreachable(base_url: &str) {
    let url = format!("{}/api/tags", base_url.trim_end_matches('/'));
    let ok = match reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
    {
        Ok(c) => c
            .get(&url)
            .send()
            .await
            .is_ok_and(|r| r.status().is_success()),
        Err(_) => false,
    };
    if !ok {
        tracing::warn!(
            target: "bluebot::llm",
            base_url = base_url,
            "ollama unreachable; classifier calls will fail fast as llm_error"
        );
    }
}
