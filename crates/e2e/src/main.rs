#![allow(clippy::double_must_use)]
use async_trait::async_trait;
use serenity::all::{Context, EventHandler, Message, Ready};
use tokio::sync::mpsc::UnboundedSender;

#[derive(serde::Deserialize, Debug)]
struct TestSuite {
    tests: Vec<TestCase>,
}

#[derive(serde::Deserialize, Debug)]
struct TestCase {
    name: String,
    sender: String, // "human" or "bot"
    message: String,
    expect: Option<String>,
    expect_no_response: Option<bool>,
    expect_any_response: Option<bool>,
    timeout_ms: Option<u64>,
    mock_user_id: Option<u64>,
    isolate_bot: Option<String>,
}

struct TestListener {
    msg_tx: UnboundedSender<Message>,
    channel_id: u64,
}

#[async_trait]
impl EventHandler for TestListener {
    async fn ready(&self, _ctx: Context, ready: Ready) {
        tracing::info!("E2E Listener: Connected as {}", ready.user.name);
    }

    async fn message(&self, _ctx: Context, msg: Message) {
        if msg.channel_id.get() == self.channel_id {
            let _ = self.msg_tx.send(msg);
        }
    }
}

/// Placeholder a suite `message` can use for a direct `<@id>` mention of the
/// bot account under test. The id is only known at runtime (it is whatever
/// `DISCORD_TOKEN` logs in as), so suites cannot hard-code it.
const BOT_MENTION_PLACEHOLDER: &str = "{bot_mention}";

/// Expand runtime placeholders in a suite message.
fn render_message(template: &str, bot_user_id: u64) -> String {
    template.replace(BOT_MENTION_PLACEHOLDER, &format!("<@{bot_user_id}>"))
}

/// Everything a bot response shows as text: the message content plus every
/// embed's title, description and field names/values, newline-joined. `expect`
/// is matched against this, so suites can assert on embed-only posts (e.g. the
/// Ragtime lobby) as well as plain replies.
fn response_text(msg: &Message) -> String {
    let mut parts = vec![msg.content.clone()];
    for embed in &msg.embeds {
        parts.extend(embed.title.clone());
        parts.extend(embed.description.clone());
        for field in &embed.fields {
            parts.push(field.name.clone());
            parts.push(field.value.clone());
        }
    }
    parts.retain(|p| !p.is_empty());
    parts.join("\n")
}

/// Seconds to wait after spawning bots before testing (`E2E_STARTUP_WAIT_SECS`,
/// default 5).
fn startup_wait_secs() -> u64 {
    std::env::var("E2E_STARTUP_WAIT_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(5)
}

fn get_default_suite_content() -> String {
    r#"{
  "tests": [
    {
      "name": "Bunkbot ping response",
      "sender": "human",
      "message": "ping bunkbot",
      "expect": "Pong from bunkbot!",
      "timeout_ms": 2500
    },
    {
      "name": "Bunkbot ignores bot pings",
      "sender": "bot",
      "message": "ping bunkbot",
      "expect_no_response": true,
      "timeout_ms": 2500
    },
    {
      "name": "Bluebot trigger on 'blue'",
      "sender": "human",
      "message": "Did somebody say blue?",
      "expect": "Did somebody say Blu?",
      "timeout_ms": 2500
    },
    {
      "name": "Bluebot ignores bot trigger",
      "sender": "bot",
      "message": "Did somebody say blue?",
      "expect_no_response": true,
      "timeout_ms": 2500
    },
    {
      "name": "Bluebot word boundary trigger failure",
      "sender": "human",
      "message": "This bluetooth speaker is great",
      "expect_no_response": true,
      "timeout_ms": 2500
    }
  ]
}"#
    .to_string()
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // 1. Initialize logging — use the shared OTEL pipeline per AGENTS.md
    let _telemetry = starbunk::telemetry::init("starbunk-e2e")?;

    tracing::info!("E2E Runner: Starting test run");

    // 2. Load required E2E configuration
    let token = std::env::var("DISCORD_TOKEN")
        .map_err(|_| anyhow::anyhow!("DISCORD_TOKEN environment variable is required"))?;
    let channel_id_val = std::env::var("E2E_CHANNEL_ID")
        .map_err(|_| anyhow::anyhow!("E2E_CHANNEL_ID environment variable is required"))?
        .parse::<u64>()
        .map_err(|e| anyhow::anyhow!("invalid E2E_CHANNEL_ID: {}", e))?;

    // 3. Start listener client to monitor Discord channel responses
    let (msg_tx, mut msg_rx) = tokio::sync::mpsc::unbounded_channel::<Message>();
    let listener = TestListener {
        msg_tx,
        channel_id: channel_id_val,
    };

    let intents = serenity::all::GatewayIntents::GUILD_MESSAGES
        | serenity::all::GatewayIntents::MESSAGE_CONTENT;

    let mut client = serenity::Client::builder(&token, intents)
        .event_handler(listener)
        .await
        .map_err(|e| anyhow::anyhow!("failed to build listener client: {}", e))?;

    let http = client.http.clone();

    tokio::spawn(async move {
        if let Err(e) = client.start().await {
            tracing::error!("Listener client exited with error: {}", e);
        }
    });

    // Wait for client to connect and initialize cache
    tracing::info!("E2E Runner: Waiting for Discord Gateway connections...");
    tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;

    // Retrieve bot account details
    let current_user = http
        .get_current_user()
        .await
        .map_err(|e| anyhow::anyhow!("failed to retrieve bot profile: {}", e))?;
    let bot_user_id = current_user.id;
    tracing::info!(
        "E2E Runner: Verified Bot account: {} (ID: {})",
        current_user.name,
        bot_user_id
    );

    // 4. Fetch or create E2E webhook
    let channel_id = serenity::all::ChannelId::new(channel_id_val);
    let webhooks = channel_id
        .webhooks(&http)
        .await
        .map_err(|e| anyhow::anyhow!("failed to retrieve channel webhooks: {}", e))?;

    let webhook = if let Some(wh) = webhooks
        .into_iter()
        .find(|w| w.name.as_deref() == Some("Starbunk E2E Webhook"))
    {
        wh
    } else {
        tracing::info!(
            "E2E Runner: Creating 'Starbunk E2E Webhook' in channel {}",
            channel_id
        );
        channel_id
            .create_webhook(
                &http,
                serenity::all::CreateWebhook::new("Starbunk E2E Webhook"),
            )
            .await
            .map_err(|e| anyhow::anyhow!("failed to create E2E webhook: {}", e))?
    };

    let webhook_url = webhook
        .url()
        .map_err(|e| anyhow::anyhow!("failed to resolve webhook URL: {}", e))?;
    // Do not log webhook_url — it contains the secret token
    tracing::info!(webhook_id = %webhook.id, "E2E Runner: Resolved webhook");

    // 5. Configure environment variables for the bots
    std::env::set_var("E2E_WEBHOOK_ID", webhook.id.to_string());
    // E2E mode must be enabled for E2eDebugHandler to activate
    std::env::set_var("E2E_MODE", "true");

    // 6. Spawn configured bots in background tasks (if E2E_START_BOTS is true)
    let e2e_start_bots = std::env::var("E2E_START_BOTS")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(true);

    if e2e_start_bots {
        if std::env::var("E2E_GUILD_ID").is_err() {
            anyhow::bail!(
                "E2E_GUILD_ID must be set when E2E_START_BOTS=true — \
                 spawned bots require a guild ID to operate in E2E mode"
            );
        }
        let bots_env =
            std::env::var("E2E_TEST_BOTS").unwrap_or_else(|_| "bunkbot,bluebot".to_string());
        let bots: Vec<&str> = bots_env.split(',').map(|s| s.trim()).collect();
        tracing::info!("E2E Runner: Spawning bots inside runner: {:?}", bots);

        for bot in bots {
            match bot {
                "bluebot" => {
                    tokio::spawn(async {
                        if let Err(e) = bluebot::run().await {
                            tracing::error!("bluebot exited with error: {}", e);
                        }
                    });
                }
                "bunkbot" => {
                    tokio::spawn(async {
                        if let Err(e) = bunkbot::run().await {
                            tracing::error!("bunkbot exited with error: {}", e);
                        }
                    });
                }
                "covabot" => {
                    tokio::spawn(async {
                        if let Err(e) = covabot::run().await {
                            tracing::error!("covabot exited with error: {}", e);
                        }
                    });
                }
                "djcova" => {
                    tokio::spawn(async {
                        if let Err(e) = djcova::run().await {
                            tracing::error!("djcova exited with error: {}", e);
                        }
                    });
                }
                "ragtime" => {
                    tokio::spawn(async {
                        let conn_str = std::env::var("DATABASE_URL").unwrap_or_else(|_| {
                            "postgres://postgres:***@localhost:5432/starbunk".to_string()
                        });
                        if let Err(e) = ragtime::run(&conn_str).await {
                            tracing::error!("ragtime exited with error: {}", e);
                        }
                    });
                }
                "ratbot" => {
                    tokio::spawn(async {
                        let data_path = std::env::var("RATMAS_DATA_PATH")
                            .unwrap_or_else(|_| ratbot::DEFAULT_DATA_PATH.to_string());
                        let cfg_path = std::env::var("RATMAS_CONFIG_PATH").unwrap_or_else(|_| {
                            ratbot::ratmas::config::DEFAULT_CONFIG_PATH.to_string()
                        });
                        if let Err(e) = ratbot::run(
                            std::path::Path::new(&data_path),
                            std::path::Path::new(&cfg_path),
                        )
                        .await
                        {
                            tracing::error!("ratbot exited with error: {}", e);
                        }
                    });
                }
                _ => {
                    tracing::warn!("Unknown bot configured for E2E: {}", bot);
                }
            }
        }
        // Give spawned bots a moment to connect to Gateway and log in.
        // DB-backed bots (ragtime) run migrations first, so CI can raise this
        // with E2E_STARTUP_WAIT_SECS.
        tokio::time::sleep(tokio::time::Duration::from_secs(startup_wait_secs())).await;

        // 6b. Run health checks against the /health endpoints of spawned bots
        let bots_env =
            std::env::var("E2E_TEST_BOTS").unwrap_or_else(|_| "bunkbot,bluebot".to_string());
        let bots: Vec<&str> = bots_env.split(',').map(|s| s.trim()).collect();
        tracing::info!(
            "E2E Runner: Querying /health endpoints for spawned bots: {:?}",
            bots
        );

        let reqwest_client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(2))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        for bot in &bots {
            let port = match *bot {
                "bluebot" => 8081,
                "bunkbot" => 8082,
                "covabot" => 8083,
                "djcova" => 8084,
                _ => {
                    tracing::warn!("E2E Runner: Unknown bot '{}', skipping health check", bot);
                    continue;
                }
            };
            let url = format!("http://localhost:{}/health", port);
            tracing::info!("E2E Runner: Checking health of {} at {}", bot, url);
            match reqwest_client.get(&url).send().await {
                Ok(resp) => {
                    if resp.status().is_success() {
                        match resp.text().await {
                            Ok(body) => {
                                if body.trim() == "{\"status\":\"ok\"}" {
                                    tracing::info!(
                                        "E2E Runner: Health check for {} succeeded: {}",
                                        bot,
                                        body
                                    );
                                } else {
                                    anyhow::bail!(
                                        "E2E Runner: Health check for {} succeeded but returned unexpected body: {:?}",
                                        bot,
                                        body
                                    );
                                }
                            }
                            Err(e) => {
                                anyhow::bail!(
                                    "E2E Runner: Health check for {} succeeded but body could not be read: {}",
                                    bot,
                                    e
                                );
                            }
                        }
                    } else {
                        anyhow::bail!(
                            "E2E Runner: Health check for {} returned failure status: {}",
                            bot,
                            resp.status()
                        );
                    }
                }
                Err(e) => {
                    anyhow::bail!(
                        "E2E Runner: Health check for {} failed to connect: {}",
                        bot,
                        e
                    );
                }
            }
        }
        tracing::info!("E2E Runner: All spawned bots' health checks passed.");
    }

    // 7. Parse test suite configuration. An explicit E2E_SUITE_PATH must be
    // readable: silently falling back would run a different bot's suite.
    let suite_content = match std::env::var("E2E_SUITE_PATH") {
        Ok(path) => std::fs::read_to_string(&path)
            .map_err(|e| anyhow::anyhow!("cannot read E2E_SUITE_PATH {}: {}", path, e))?,
        Err(_) => {
            let default_path =
                format!("{}/suites/bunkbot_bluebot.json", env!("CARGO_MANIFEST_DIR"));
            std::fs::read_to_string(&default_path).unwrap_or_else(|_| {
                tracing::info!("E2E Runner: E2E_SUITE_PATH not set and default suite not readable. Falling back to default built-in test suite.");
                get_default_suite_content()
            })
        }
    };

    let suite: TestSuite = serde_json::from_str(&suite_content)
        .map_err(|e| anyhow::anyhow!("failed to parse test suite JSON: {}", e))?;

    // 8. Execute E2E test suite
    let reqwest_client = reqwest::Client::new();
    let mut passed = 0;
    let mut failed = 0;
    let total = suite.tests.len();

    tracing::info!(
        "E2E Runner: Executing {} tests against channel {}",
        total,
        channel_id_val
    );

    for (i, test) in suite.tests.iter().enumerate() {
        tracing::info!("[E2E Test {}/{}] Running: {}", i + 1, total, test.name);

        // Flush any lingering message events
        while msg_rx.try_recv().is_ok() {}

        // 1. Bot isolation setup — save original states so they can be restored after the test
        // Each entry is (bot_name, was_enabled, original_frequency)
        let mut original_bot_states: Vec<(String, bool, Option<u64>)> = Vec::new();
        let admin_token = std::env::var("BUNKBOT_ADMIN_TOKEN").unwrap_or_default();

        if let Some(target_bot) = &test.isolate_bot {
            tracing::info!("E2E Runner: Isolating bot '{}'", target_bot);

            // Get all bots
            let status_res = reqwest_client
                .get("http://127.0.0.1:8082/api/bots/status")
                .send()
                .await;

            if let Ok(resp) = status_res {
                if let Ok(bots) = resp.json::<Vec<serde_json::Value>>().await {
                    for bot in &bots {
                        if let Some(name) = bot["name"].as_str() {
                            // Save original state before modifying
                            let was_enabled = bot["enabled"].as_bool().unwrap_or(true);
                            let orig_frequency = bot["current_frequency"]
                                .as_u64()
                                .or_else(|| bot["original_frequency"].as_u64());
                            original_bot_states.push((
                                name.to_string(),
                                was_enabled,
                                orig_frequency,
                            ));

                            if name == target_bot {
                                // Enable target bot
                                let _ = reqwest_client
                                    .post(format!("http://127.0.0.1:8082/api/bots/{}/enable", name))
                                    .header("Authorization", format!("Bearer {}", admin_token))
                                    .send()
                                    .await;

                                // Set frequency to 100
                                let _ = reqwest_client
                                    .post(format!(
                                        "http://127.0.0.1:8082/api/bots/{}/frequency",
                                        name
                                    ))
                                    .header("Authorization", format!("Bearer {}", admin_token))
                                    .json(&serde_json::json!({"frequency": 100}))
                                    .send()
                                    .await;
                            } else {
                                // Disable all other bots
                                let _ = reqwest_client
                                    .post(format!(
                                        "http://127.0.0.1:8082/api/bots/{}/disable",
                                        name
                                    ))
                                    .header("Authorization", format!("Bearer {}", admin_token))
                                    .send()
                                    .await;
                            }
                        }
                    }
                }
            } else {
                tracing::warn!(
                    "E2E Runner: Failed to contact BunkBot API to isolate bot. Test may fail."
                );
            }
        }

        // Format E2E payload prefix to flag simulated bot/human authors
        let message = render_message(&test.message, bot_user_id.get());
        let payload_content = match test.sender.as_str() {
            "bot" => format!("[E2E_BOT] {}", message),
            "mock_user" => format!(
                "[E2E_MOCK_USER:{}] {}",
                test.mock_user_id.unwrap_or(0),
                message
            ),
            _ => format!("[E2E_HUMAN] {}", message),
        };

        let payload = serde_json::json!({
            "content": payload_content,
            "username": if test.sender == "bot" { "E2E_Simulated_Bot" } else { "E2E_Simulated_Human" }
        });

        // Fire the test message via Discord Webhook; treat non-2xx as errors
        let send_res = reqwest_client
            .post(&webhook_url)
            .json(&payload)
            .send()
            .await
            .and_then(|r| r.error_for_status());

        // Track whether this test passed or failed; always run teardown at the end
        let mut test_failed_early = false;
        if let Err(e) = send_res {
            tracing::error!("FAILED: Webhook request failed: {}", e);
            failed += 1;
            test_failed_early = true;
        }

        if !test_failed_early {
            // Wait for bot response with configured timeout
            let timeout_ms = test.timeout_ms.unwrap_or(2500);
            let timeout_dur = tokio::time::Duration::from_millis(timeout_ms);
            let start = tokio::time::Instant::now();

            let mut got_expected = false;
            let mut got_unexpected = false;
            let mut last_response = String::new();

            loop {
                let elapsed = start.elapsed();
                if elapsed >= timeout_dur {
                    break;
                }

                let remaining = timeout_dur - elapsed;
                match tokio::time::timeout(remaining, msg_rx.recv()).await {
                    Ok(Some(msg)) => {
                        // Check if the message is from our bot's user account (bot under test)
                        if msg.author.id == bot_user_id {
                            last_response = response_text(&msg);
                            if let Some(ref expected) = test.expect {
                                if last_response.contains(expected) {
                                    got_expected = true;
                                    break;
                                } else {
                                    got_unexpected = true;
                                }
                            } else if test.expect_any_response.unwrap_or(false) {
                                got_expected = true;
                                break;
                            } else if test.expect_no_response.unwrap_or(false) {
                                got_unexpected = true;
                            }
                        }
                    }
                    Ok(None) => break,
                    Err(_) => break, // Timeout elapsed
                }
            }

            let success = if test.expect_no_response.unwrap_or(false) {
                !got_unexpected
            } else if test.expect_any_response.unwrap_or(false) {
                got_expected
            } else {
                got_expected && !got_unexpected
            };

            if success {
                tracing::info!("PASSED: {}", test.name);
                passed += 1;
            } else {
                if test.expect_no_response.unwrap_or(false) {
                    tracing::error!(
                        "FAILED: {}. Expected no reply, but bot sent a message: {:?}",
                        test.name,
                        last_response
                    );
                } else {
                    tracing::error!(
                        "FAILED: {}. Expected matching: {:?}. Got response: {:?}",
                        test.name,
                        test.expect,
                        last_response
                    );
                }
                failed += 1;
            }
        }

        // 2. Bot isolation teardown — restore original bot states after the test
        if !original_bot_states.is_empty() {
            tracing::info!("E2E Runner: Restoring bot states after isolation");
            for (name, was_enabled, orig_frequency) in &original_bot_states {
                // Restore enabled/disabled state
                if *was_enabled {
                    let _ = reqwest_client
                        .post(format!("http://127.0.0.1:8082/api/bots/{}/enable", name))
                        .header("Authorization", format!("Bearer {}", admin_token))
                        .send()
                        .await;
                } else {
                    let _ = reqwest_client
                        .post(format!("http://127.0.0.1:8082/api/bots/{}/disable", name))
                        .header("Authorization", format!("Bearer {}", admin_token))
                        .send()
                        .await;
                }

                // Restore original frequency if it was recorded
                if let Some(freq) = orig_frequency {
                    let _ = reqwest_client
                        .post(format!("http://127.0.0.1:8082/api/bots/{}/frequency", name))
                        .header("Authorization", format!("Bearer {}", admin_token))
                        .json(&serde_json::json!({"frequency": freq}))
                        .send()
                        .await;
                }
            }
            tracing::info!("E2E Runner: Bot states restored");
        }
    }

    let success_rate = (passed as f64 / total as f64) * 100.0;
    tracing::info!("========================================");
    tracing::info!("E2E RUN SUMMARY:");
    tracing::info!("Total:   {}", total);
    tracing::info!("Passed:  {} ({:.1}%)", passed, success_rate);
    tracing::info!("Failed:  {}", failed);
    tracing::info!("========================================");

    if failed > 0 {
        tracing::error!("E2E Suite failed: {} tests failed.", failed);
        std::process::exit(1);
    } else {
        tracing::info!("E2E Suite completed successfully.");
        std::process::exit(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn suites_dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("suites")
    }

    fn load_suite(name: &str) -> TestSuite {
        let raw = std::fs::read_to_string(suites_dir().join(name)).expect("suite file readable");
        serde_json::from_str(&raw).unwrap_or_else(|e| panic!("{name} is not a valid suite: {e}"))
    }

    #[test]
    fn every_committed_suite_parses() {
        let mut seen = 0;
        for entry in std::fs::read_dir(suites_dir()).expect("suites dir") {
            let path = entry.expect("dir entry").path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let suite = load_suite(&name);
            assert!(!suite.tests.is_empty(), "{name} has no tests");
            seen += 1;
        }
        assert!(seen > 0, "no suites found");
    }

    #[test]
    fn bot_mention_placeholder_expands_to_a_direct_mention() {
        assert_eq!(render_message("{bot_mention} trivia?", 42), "<@42> trivia?");
        assert_eq!(render_message("no placeholder", 42), "no placeholder");
    }

    #[test]
    fn response_text_includes_embed_title_description_and_fields() {
        let msg: Message = serde_json::from_value(serde_json::json!({
            "id": "1",
            "channel_id": "2",
            "author": {"id": "3", "username": "bot", "discriminator": "0000", "avatar": null},
            "content": "",
            "timestamp": "2026-10-11T00:00:00Z",
            "edited_timestamp": null,
            "tts": false,
            "mention_everyone": false,
            "mentions": [],
            "mention_roles": [],
            "attachments": [],
            "embeds": [{
                "title": "Ragtime contest",
                "description": "Hosted by <@7>.",
                "fields": [{"name": "Players", "value": "none yet", "inline": false}]
            }],
            "pinned": false,
            "type": 0
        }))
        .expect("message fixture deserializes");
        let text = response_text(&msg);
        assert!(text.contains("Ragtime contest"), "{text}");
        assert!(text.contains("Hosted by <@7>."), "{text}");
        assert!(text.contains("none yet"), "{text}");
    }

    /// The Ragtime suite drives only what a webhook can drive (its
    /// `not_covered` list says why the rest lives in
    /// `crates/ragtime/tests/discord_wiring.rs`). Its lobby step must mention
    /// the bot under test via the runtime placeholder, as a human.
    #[test]
    fn ragtime_suite_opens_the_lobby_with_a_runtime_mention() {
        let suite = load_suite("ragtime.json");
        let lobby = suite.tests.first().expect("ragtime suite is not empty");
        assert_eq!(lobby.expect.as_deref(), Some("Ragtime contest"));
        assert!(lobby.message.contains(BOT_MENTION_PLACEHOLDER));
        assert_eq!(lobby.sender, "human");
    }
}
