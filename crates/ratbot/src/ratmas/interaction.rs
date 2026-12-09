//! Offline interaction-boundary seams for `/ratmas start`, the wishlist modal
//! and `/ratmas assign`. The serenity glue (`crate::commands`) calls these.

use super::assign::{run_assign, AssignError, DmSender, Member};
use super::registry::RatmasStore;
use super::year::role_name;
use async_trait::async_trait;
use rand::Rng;
use serenity::all::UserId;

/// Prefix of the wishlist button/modal custom_id; the year follows the colon.
pub const WISHLIST_ID_PREFIX: &str = "ratmas_wishlist:";

/// custom_id for the wishlist button/modal of `year`.
pub fn wishlist_custom_id(year: i32) -> String {
    format!("{WISHLIST_ID_PREFIX}{year}")
}

/// Parse the year back out of a wishlist custom_id.
pub fn parse_wishlist_custom_id(id: &str) -> Option<i32> {
    id.strip_prefix(WISHLIST_ID_PREFIX)?.parse().ok()
}

/// DM sent by `/ratmas start`: explanatory text plus a wishlist button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WishlistPrompt {
    pub text: String,
    /// custom_id of the button that opens the wishlist modal.
    pub button_custom_id: String,
}

#[async_trait]
pub trait PromptSender: Send + Sync {
    async fn send_prompt(&self, user: UserId, prompt: &WishlistPrompt) -> Result<(), String>;
}

/// Reply to a slash command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandReply {
    pub content: String,
    pub ephemeral: bool,
}

impl CommandReply {
    fn ephemeral(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            ephemeral: true,
        }
    }
}

/// `/ratmas start`: DM every member holding `ratmas-<year>` a wishlist button.
pub async fn run_start(year: i32, members: &[Member], sender: &dyn PromptSender) -> CommandReply {
    let role = role_name(year);
    if members.is_empty() {
        return CommandReply::ephemeral(format!(
            "No members hold the `{role}` role. Assign it first, then run `/ratmas start` again."
        ));
    }
    let prompt = WishlistPrompt {
        text: format!(
            "🎄 Ratmas {year}: you hold the `{role}` role, so you're in the Secret Santa! \
             Press the button below and submit your Amazon wishlist URL. \
             You can press it again later to replace your wishlist."
        ),
        button_custom_id: wishlist_custom_id(year),
    };
    let mut failed = Vec::new();
    for m in members {
        if let Err(e) = sender.send_prompt(m.id, &prompt).await {
            tracing::warn!(bot = "ratbot", year, user = %m.id, err = %e, "start DM failed");
            failed.push(format!("<@{}>", m.id.get()));
        }
    }
    let mut content = format!(
        "Sent the wishlist prompt to {} of {} members holding `{role}`.",
        members.len() - failed.len(),
        members.len()
    );
    if !failed.is_empty() {
        content.push_str(&format!("\nCould not DM: {}", failed.join(", ")));
    }
    CommandReply::ephemeral(content)
}

/// True for an `http(s)` URL pointing at an Amazon (or short-link) host.
fn is_amazon_url(url: &str) -> bool {
    let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return false;
    };
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_lowercase();
    !host.contains(char::is_whitespace)
        && (host.contains("amazon.") || host.contains("amzn.") || host == "a.co")
}

/// Wishlist modal submit: persist the URL for (year, user).
pub fn handle_modal_submit(
    year: i32,
    user: UserId,
    url: &str,
    store: &dyn RatmasStore,
) -> anyhow::Result<CommandReply> {
    let url = url.trim();
    if !is_amazon_url(url) {
        return Ok(CommandReply::ephemeral(
            "That doesn't look like an Amazon wishlist URL. Press the button and try again.",
        ));
    }
    store.save_wishlist(year, user, url)?;
    Ok(CommandReply::ephemeral(format!(
        "Saved your Ratmas {year} wishlist. Press the button again any time to replace it."
    )))
}

/// `/ratmas assign`: run assignment and wrap the result as a reply.
pub async fn handle_assign_command<R: Rng + Send>(
    year: i32,
    members: &[Member],
    store: &dyn RatmasStore,
    dm: &dyn DmSender,
    rng: &mut R,
) -> CommandReply {
    match run_assign(year, members, store, dm, rng).await {
        Ok(out) => CommandReply::ephemeral(out.admin_summary),
        Err(AssignError::AlreadyAssigned) => CommandReply::ephemeral(format!(
            "Assignments already exist for {year}; refusing to reassign."
        )),
        Err(AssignError::NotEnoughParticipants) => CommandReply::ephemeral(
            "Need at least 2 registered participants (holding the role) to assign.",
        ),
        Err(AssignError::Store(e)) => {
            tracing::error!(bot = "ratbot", year, err = %e, "assign store error");
            CommandReply::ephemeral("Storage error while assigning; nothing was sent.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};
    use std::collections::HashMap;
    use std::sync::Mutex;

    #[derive(Default)]
    struct MemStore {
        wish: Mutex<HashMap<(i32, UserId), String>>,
        pairs: Mutex<HashMap<i32, Vec<(UserId, UserId)>>>,
    }
    impl RatmasStore for MemStore {
        fn save_wishlist(&self, y: i32, u: UserId, url: &str) -> anyhow::Result<()> {
            self.wish.lock().expect("lock").insert((y, u), url.into());
            Ok(())
        }
        fn get_wishlist(&self, y: i32, u: UserId) -> anyhow::Result<Option<String>> {
            Ok(self.wish.lock().expect("lock").get(&(y, u)).cloned())
        }
        fn registered(&self, y: i32) -> anyhow::Result<Vec<UserId>> {
            Ok(self
                .wish
                .lock()
                .expect("lock")
                .keys()
                .filter(|(yy, _)| *yy == y)
                .map(|(_, u)| *u)
                .collect())
        }
        fn has_assignments(&self, y: i32) -> anyhow::Result<bool> {
            Ok(self.pairs.lock().expect("lock").contains_key(&y))
        }
        fn save_assignments(&self, y: i32, p: &[(UserId, UserId)]) -> anyhow::Result<()> {
            self.pairs.lock().expect("lock").insert(y, p.to_vec());
            Ok(())
        }
    }

    #[derive(Default)]
    struct FakePrompts {
        sent: Mutex<Vec<(UserId, WishlistPrompt)>>,
    }
    #[async_trait]
    impl PromptSender for FakePrompts {
        async fn send_prompt(&self, user: UserId, prompt: &WishlistPrompt) -> Result<(), String> {
            self.sent.lock().expect("lock").push((user, prompt.clone()));
            Ok(())
        }
    }

    #[derive(Default)]
    struct FakeDm {
        sent: Mutex<Vec<(UserId, String)>>,
    }
    #[async_trait]
    impl DmSender for FakeDm {
        async fn send_dm(&self, user: UserId, text: &str) -> Result<(), String> {
            self.sent.lock().expect("lock").push((user, text.into()));
            Ok(())
        }
    }

    fn members(n: u64) -> Vec<Member> {
        (1..=n)
            .map(|i| Member {
                id: UserId::new(i),
                name: format!("Member{i}Name"),
            })
            .collect()
    }

    #[tokio::test]
    async fn start_dms_each_role_member_a_wishlist_button_for_the_role() {
        let prompts = FakePrompts::default();
        run_start(2026, &members(3), &prompts).await;
        let sent = prompts.sent.lock().expect("lock");
        assert_eq!(sent.len(), 3, "one prompt per role member");
        for (i, (user, prompt)) in sent.iter().enumerate() {
            assert_eq!(user.get(), i as u64 + 1);
            assert!(prompt.text.contains("ratmas-2026"), "{}", prompt.text);
            assert!(!prompt.button_custom_id.is_empty(), "wishlist button");
        }
    }

    #[tokio::test]
    async fn start_reply_is_ephemeral() {
        let prompts = FakePrompts::default();
        let reply = run_start(2026, &members(2), &prompts).await;
        assert!(reply.ephemeral);
        assert!(!reply.content.is_empty());
    }

    #[test]
    fn modal_submit_saves_the_wishlist() {
        let store = MemStore::default();
        let url = "https://amazon.com/hz/wishlist/ls/ABC";
        handle_modal_submit(2026, UserId::new(7), url, &store).expect("submit");
        assert_eq!(
            store
                .get_wishlist(2026, UserId::new(7))
                .expect("get")
                .as_deref(),
            Some(url)
        );
    }

    #[tokio::test]
    async fn assign_command_replies_ephemerally_without_pairings() {
        let store = MemStore::default();
        for i in 1..=4u64 {
            store
                .save_wishlist(2026, UserId::new(i), &format!("https://a/{i}"))
                .expect("save");
        }
        let dm = FakeDm::default();
        let mut rng = StdRng::seed_from_u64(4);
        let reply = handle_assign_command(2026, &members(4), &store, &dm, &mut rng).await;
        assert!(reply.ephemeral, "assign reply must be ephemeral");
        assert!(!reply.content.is_empty());
        assert!(!reply.content.contains("Member1Name"));
    }

    #[tokio::test]
    async fn assign_command_refusal_is_also_ephemeral() {
        let store = MemStore::default();
        store
            .save_assignments(2026, &[(UserId::new(1), UserId::new(2))])
            .expect("seed");
        let dm = FakeDm::default();
        let mut rng = StdRng::seed_from_u64(4);
        let reply = handle_assign_command(2026, &members(4), &store, &dm, &mut rng).await;
        assert!(reply.ephemeral);
        assert!(!reply.content.is_empty());
    }

    #[test]
    fn modal_submit_rejects_non_amazon_urls() {
        let store = MemStore::default();
        for bad in [
            "",
            "not a url",
            "https://evil.example/amazon.com",
            "ftp://amazon.com/x",
        ] {
            let r = handle_modal_submit(2026, UserId::new(7), bad, &store).expect("ok");
            assert!(r.ephemeral);
            assert_eq!(
                store.get_wishlist(2026, UserId::new(7)).expect("get"),
                None,
                "{bad}"
            );
        }
    }

    #[test]
    fn custom_id_round_trips_year() {
        assert_eq!(
            parse_wishlist_custom_id(&wishlist_custom_id(2026)),
            Some(2026)
        );
        assert_eq!(parse_wishlist_custom_id("other:2026"), None);
    }
}
