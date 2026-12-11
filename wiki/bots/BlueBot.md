# BlueBot

> Pattern-matching bot for "blue" / Blue Mage references.

## Goals & Purpose

BlueBot detects any message that references "blue" or Blue Mage and replies with
the classic catchphrase: **"Did somebody say Blu?"**

It is inspired by the starbunk-js BlueBot. The Rust implementation prioritises a
clean, extensible architecture so that the trigger mechanism can be swapped or
augmented (e.g. with an LLM) without restructuring the bot.

## Architecture

### Strategy pattern

Bot-specific detection logic lives in `src/bots/bluebot/` alongside the module entry.
The shared dispatcher and interface live in `src/shared/replybot/` — every
reply-style bot uses them. The central abstraction is the `Strategy` trait:

```rust
pub trait Strategy: Send + Sync {
    fn name(&self) -> &str;
    fn should_trigger(&self, ctx: &Context, msg: &Message) -> bool;
    fn response(&self, ctx: &Context, msg: &Message) -> String;
}
```

`ReplyBot` holds an ordered `Vec<Arc<dyn Strategy>>` and dispatches to the first that
triggers. Adding behaviour means adding a `Strategy` — nothing else changes.

### Current strategies

| Strategy | Trigger | Response |
|---|---|---|
| `BlueStrategy` | Regex match on "blue" variants | `"Did somebody say Blu?"` |

### Extensibility roadmap

- **LLM trigger** — swap or layer an LLM call alongside the regex by
  implementing a new `Strategy` and passing it to `ReplyBot::new`.
- **Reply window** — a stateful strategy that opens a follow-up window after
  a blue detection, triggering on short confirmations within N minutes.
- **Enemy user** — a strategy that returns a hostile response for a specific
  user ID configured via environment variable.
- **Response variation** — extend `BlueStrategy::response` to pick randomly
  from a list, or delegate to an LLM for generated replies.

### Pattern coverage

The regex (`BLUE_PATTERN` in `src/bots/bluebot/strategy.rs`) matches:

| Variant | Example |
|---|---|
| Plain colour | `blue`, `Blue`, `BLUE` |
| Extended vowels | `bloo`, `bluu`, `blooo` |
| Archaic spelling | `blew` |
| French | `bleu` |
| Spanish | `azul` |
| German | `blau` |
| Bot name | `bluebot` |

Word-bounded to prevent false positives on compound words:

| Non-matching | Why |
|---|---|
| `bluetooth` | compound word |
| `blueprint` | compound word |
| `blueberry` | compound word |

### Rate limiting

- Standard blue replies: 5-minute cooldown per channel.
- Rare/special replies: 24-hour cooldown.

## Environment Variables

All optional. The LLM classifier is **inert unless `BLUEBOT_LLM_MODE` is `shadow` or `live`**; `off` and `shadow` are implemented (sending = B4; `live` currently behaves like `shadow`). Spec: `docs/plans/starbunk-rs/2026-12-09-spec-bluebot-llm-classifier.md`.

| Env | Default |
|---|---|
| `BLUEBOT_LLM_MODE` | `off` (`off|shadow|live`; invalid -> `off` + WARN) |
| `OLLAMA_BASE_URL` | `http://192.168.50.2:11434` |
| `BLUEBOT_LLM_MODEL` | `qwen3:8b` |
| `BLUEBOT_LLM_TIMEOUT_MS` | `1500` |
| `BLUEBOT_LLM_THRESHOLD` | `0.8` |
| `BLUEBOT_LLM_PER_CHANNEL_PER_MIN` | `6` |
| `BLUEBOT_LLM_MAX_INFLIGHT` | `2` |
| `BLUEBOT_LLM_COOLDOWN_MS` | `60000` |

### LLM classifier (B1 scaffolding)

`ReplyBot::handle` returns `true` iff a strategy fired. When it returns `false`, BlueBot runs the gate (`gate.rs`: >=3 words after stripping mentions/emoji/URLs, 300-char prompt truncation, per-channel 60 s rate limit, non-blocking semaphore) and spawns a classify task (`classifier.rs`) under `tokio::time::timeout`. The classifier never sends or mutates state.

### Shadow mode (B2)

With `BLUEBOT_LLM_MODE=shadow`, every classified message emits exactly one `tracing::info!` event, target `bluebot::llm`, with `llm_shadow=true`, `mode`, `channel_id`, `message_id`, `text` (<=300 chars, user/role mentions stripped), `verdict` (JSON), `is_blue`, `kind`, `confidence`, `outcome`, `latency_ms`, `model`. Outcomes: `negative`, `below_threshold`, `would_reply`, `timeout`, `llm_error`, `parse_error`. Author id/name are never logged or put in the prompt. Loki query: `{container="starbunk-bluebot"} |= "llm_shadow"`.

Metrics: `bluebot.llm.outcome{outcome}`, `bluebot.llm.skipped{reason}`, `bluebot.llm.latency_ms` (histogram). At startup, if mode is not `off` and Ollama is unreachable, one WARN is logged and the bot keeps running.

Rollout: set `BLUEBOT_LLM_MODE=shadow` in Portainer after merge; B3 (scoring) starts 7 days later.

## Entry Point

`src/bin/bluebot.rs` → `src/bots/bluebot::run()`.

## See Also

- [[../infrastructure/Architecture|Architecture]] — strategy pattern details
- [[../development/TDD|TDD SDLC]] — mandatory test-first workflow
