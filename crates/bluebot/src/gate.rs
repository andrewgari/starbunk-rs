//! Pure pre-spawn gate for the LLM classifier: decides whether a message that
//! no strategy handled is worth classifying.

use regex::Regex;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

pub const MIN_WORDS: usize = 3;
pub const MAX_PROMPT_CHARS: usize = 300;
const RATE_WINDOW: Duration = Duration::from_secs(60);

static NOISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"<@[!&]?\d+>|<#\d+>|<a?:\w+:\d+>|https?://\S+").expect("noise regex")
});

fn is_emoji(c: char) -> bool {
    matches!(c as u32,
        0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2300..=0x23FF | 0x2B00..=0x2BFF
        | 0xFE00..=0xFE0F | 0x200D | 0x20E3)
}

/// Content with mentions, channel links, custom emoji, URLs and unicode emoji removed.
pub fn strip_noise(content: &str) -> String {
    let s = NOISE.replace_all(content, " ");
    s.chars()
        .map(|c| if is_emoji(c) { ' ' } else { c })
        .collect()
}

pub fn word_count(content: &str) -> usize {
    strip_noise(content).split_whitespace().count()
}

/// Message text as sent to the model: truncated to 300 chars (never skipped for length).
pub fn prompt_text(content: &str) -> String {
    content.chars().take(MAX_PROMPT_CHARS).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    TooShort,
    RateLimited,
    Busy,
}

impl SkipReason {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::TooShort => "too_short",
            Self::RateLimited => "rate_limited",
            Self::Busy => "busy",
        }
    }
}

#[derive(Debug)]
pub struct GateState {
    per_channel_per_min: usize,
    windows: Mutex<HashMap<u64, VecDeque<Instant>>>,
    inflight: Arc<Semaphore>,
}

impl GateState {
    pub fn new(per_channel_per_min: usize, max_inflight: usize) -> Self {
        Self {
            per_channel_per_min,
            windows: Mutex::new(HashMap::new()),
            inflight: Arc::new(Semaphore::new(max_inflight)),
        }
    }
}

/// Ok(permit) means: spawn the classify task and hold the permit until it ends.
/// Never awaits; a full semaphore skips instead of queueing.
pub fn should_classify(
    content: &str,
    channel_id: u64,
    now: Instant,
    state: &GateState,
) -> Result<OwnedSemaphorePermit, SkipReason> {
    if word_count(content) < MIN_WORDS {
        return Err(SkipReason::TooShort);
    }
    let permit = state
        .inflight
        .clone()
        .try_acquire_owned()
        .map_err(|_| SkipReason::Busy)?;
    let mut windows = state.windows.lock().unwrap_or_else(|e| e.into_inner());
    let w = windows.entry(channel_id).or_default();
    while w
        .front()
        .is_some_and(|t| now.duration_since(*t) >= RATE_WINDOW)
    {
        w.pop_front();
    }
    if w.len() >= state.per_channel_per_min {
        return Err(SkipReason::RateLimited); // permit dropped here
    }
    w.push_back(now);
    Ok(permit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st() -> GateState {
        GateState::new(6, 2)
    }

    #[test]
    fn short_messages_skipped() {
        let t = Instant::now();
        assert_eq!(
            should_classify("two words", 1, t, &st()).unwrap_err(),
            SkipReason::TooShort
        );
        assert!(should_classify("exactly three words", 1, t, &st()).is_ok());
    }

    #[test]
    fn mention_url_emoji_only_skipped() {
        let t = Instant::now();
        for c in [
            "<@123> <@!456> <#789>",
            "https://example.com/a https://example.com/b https://example.com/c",
            "😀 😀 😀 <:pog:123> <a:x:456>",
            "<@123> hi https://x.io",
        ] {
            assert_eq!(
                should_classify(c, 1, t, &st()).unwrap_err(),
                SkipReason::TooShort,
                "{c}"
            );
        }
        assert!(should_classify("<@123> the sky looks nice https://x.io 😀", 1, t, &st()).is_ok());
    }

    #[test]
    fn seventh_message_in_a_minute_is_rate_limited() {
        let t = Instant::now();
        let s = st();
        for i in 0..6 {
            // hold nothing: permits dropped immediately
            assert!(
                should_classify("a b c d", 1, t + Duration::from_secs(i), &s).is_ok(),
                "{i}"
            );
        }
        assert_eq!(
            should_classify("a b c d", 1, t + Duration::from_secs(10), &s).unwrap_err(),
            SkipReason::RateLimited
        );
        // other channel unaffected
        assert!(should_classify("a b c d", 2, t + Duration::from_secs(10), &s).is_ok());
        // window rolls
        assert!(should_classify("a b c d", 1, t + Duration::from_secs(61), &s).is_ok());
    }

    #[test]
    fn rate_limited_attempt_does_not_leak_permit() {
        let t = Instant::now();
        let s = GateState::new(1, 1);
        let p = should_classify("a b c d", 1, t, &s).unwrap();
        drop(p);
        assert_eq!(
            should_classify("a b c d", 1, t, &s).unwrap_err(),
            SkipReason::RateLimited
        );
        assert!(should_classify("a b c d", 2, t, &s).is_ok());
    }

    #[test]
    fn full_semaphore_skips_without_awaiting() {
        let t = Instant::now();
        let s = st();
        let _a = should_classify("a b c d", 1, t, &s).unwrap();
        let _b = should_classify("a b c d", 2, t, &s).unwrap();
        assert_eq!(
            should_classify("a b c d", 3, t, &s).unwrap_err(),
            SkipReason::Busy
        );
    }

    #[test]
    fn long_text_is_truncated_not_skipped() {
        let long = "word ".repeat(200);
        assert!(should_classify(&long, 1, Instant::now(), &st()).is_ok());
        assert_eq!(prompt_text(&long).chars().count(), 300);
        assert_eq!(prompt_text("short text here"), "short text here");
    }
}
