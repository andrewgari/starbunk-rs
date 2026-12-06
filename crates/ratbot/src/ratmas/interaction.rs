//! Offline interaction-boundary seams for `/ratmas start`, the wishlist modal
//! and `/ratmas assign`. STUBS ONLY (TDD PR 1): the serenity glue calls these.

use super::assign::{AssignError, DmSender, Member};
use super::registry::RatmasStore;
use async_trait::async_trait;
use rand::Rng;
use serenity::all::UserId;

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

/// `/ratmas start`: DM every member holding `ratmas-<year>` a wishlist button.
pub async fn run_start(
    _year: i32,
    _members: &[Member],
    _sender: &dyn PromptSender,
) -> CommandReply {
    CommandReply {
        content: String::new(),
        ephemeral: false,
    }
}

/// Wishlist modal submit: persist the URL for (year, user).
pub fn handle_modal_submit(
    _year: i32,
    _user: UserId,
    _url: &str,
    _store: &dyn RatmasStore,
) -> anyhow::Result<CommandReply> {
    Ok(CommandReply {
        content: String::new(),
        ephemeral: false,
    })
}

/// `/ratmas assign`: run assignment and wrap the result as a reply.
pub async fn handle_assign_command<R: Rng + Send>(
    _year: i32,
    _members: &[Member],
    _store: &dyn RatmasStore,
    _dm: &dyn DmSender,
    _rng: &mut R,
) -> CommandReply {
    let _ = AssignError::AlreadyAssigned;
    CommandReply {
        content: String::new(),
        ephemeral: false,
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
}
