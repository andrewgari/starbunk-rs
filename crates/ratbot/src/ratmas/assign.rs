use super::derangement::derange;
use super::registry::RatmasStore;
use async_trait::async_trait;
use rand::Rng;
use serenity::all::UserId;
use std::collections::HashSet;

/// A guild member eligible for Ratmas (holds the `ratmas-<year>` role).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub id: UserId,
    pub name: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum AssignError {
    /// Assignments already exist for this year.
    AlreadyAssigned,
    /// Fewer than two registered participants.
    NotEnoughParticipants,
    Store(String),
}

/// Sends a DM to a user. Err means the DM could not be delivered.
#[async_trait]
pub trait DmSender: Send + Sync {
    async fn send_dm(&self, user: UserId, text: &str) -> Result<(), String>;
}

#[derive(Debug, PartialEq, Eq)]
pub struct AssignOutcome {
    /// Ephemeral admin reply. Must never reveal who gifts whom.
    pub admin_summary: String,
}

/// Phase 2: derange registered members, persist, DM each giver their
/// recipient's name and wishlist. DM failures are reported in the summary.
pub async fn run_assign<R: Rng + Send>(
    year: i32,
    members: &[Member],
    store: &dyn RatmasStore,
    dm: &dyn DmSender,
    rng: &mut R,
) -> Result<AssignOutcome, AssignError> {
    let store_err = |e: anyhow::Error| AssignError::Store(e.to_string());
    if store.has_assignments(year).map_err(store_err)? {
        return Err(AssignError::AlreadyAssigned);
    }
    let registered: HashSet<UserId> = store
        .registered(year)
        .map_err(store_err)?
        .into_iter()
        .collect();
    // Only registered users who still hold the role take part.
    let mut eligible: Vec<&Member> = members
        .iter()
        .filter(|m| registered.contains(&m.id))
        .collect();
    eligible.sort_by_key(|m| m.id);
    eligible.dedup_by_key(|m| m.id);
    if eligible.len() < 2 {
        return Err(AssignError::NotEnoughParticipants);
    }
    let ids: Vec<UserId> = eligible.iter().map(|m| m.id).collect();
    let assignments = derange(&ids, rng).map_err(|e| AssignError::Store(format!("{e:?}")))?;
    let pairs: Vec<(UserId, UserId)> = assignments
        .iter()
        .map(|a| (a.gifter, a.recipient))
        .collect();
    store.save_assignments(year, &pairs).map_err(store_err)?;

    let mut failed: Vec<UserId> = Vec::new();
    for (giver, recipient) in &pairs {
        let name = eligible
            .iter()
            .find(|m| m.id == *recipient)
            .map(|m| m.name.as_str())
            .unwrap_or("your recipient");
        let wishlist = store
            .get_wishlist(year, *recipient)
            .ok()
            .flatten()
            .unwrap_or_else(|| "(no wishlist on file)".to_string());
        let text = format!(
            "🎁 Ratmas {year}: you are the Secret Santa for **{name}**!\nTheir Amazon wishlist: {wishlist}"
        );
        if let Err(e) = dm.send_dm(*giver, &text).await {
            tracing::warn!(bot = "ratbot", year, giver = %giver, err = %e, "assignment DM failed");
            failed.push(*giver);
        }
    }

    let mut summary = format!(
        "Assignments created for {year}: {} participants, {} DMs sent.",
        pairs.len(),
        pairs.len() - failed.len()
    );
    if !failed.is_empty() {
        let who: Vec<String> = failed.iter().map(|u| format!("<@{}>", u.get())).collect();
        summary.push_str(&format!(
            "\nCould not DM: {} (their DMs are likely closed; ask them to open DMs).",
            who.join(", ")
        ));
    }
    Ok(AssignOutcome {
        admin_summary: summary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};
    use std::collections::{HashMap, HashSet};
    use std::sync::Mutex;

    /// Fully working in-memory store, so tests fail only on `run_assign`.
    #[derive(Default)]
    struct MemStore {
        wish: Mutex<HashMap<(i32, UserId), String>>,
        pairs: Mutex<HashMap<i32, Vec<(UserId, UserId)>>>,
    }
    impl RatmasStore for MemStore {
        fn save_wishlist(&self, y: i32, u: UserId, url: &str) -> anyhow::Result<()> {
            self.wish
                .lock()
                .expect("lock")
                .insert((y, u), url.to_string());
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
    struct FakeDm {
        sent: Mutex<Vec<(UserId, String)>>,
        fail_for: HashSet<UserId>,
    }
    #[async_trait]
    impl DmSender for FakeDm {
        async fn send_dm(&self, user: UserId, text: &str) -> Result<(), String> {
            if self.fail_for.contains(&user) {
                return Err("Cannot send messages to this user".into());
            }
            self.sent
                .lock()
                .expect("lock")
                .push((user, text.to_string()));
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

    fn url(i: u64) -> String {
        format!("https://amazon.com/hz/wishlist/ls/LIST{i}X")
    }

    fn registered_store(n: u64) -> MemStore {
        let s = MemStore::default();
        for i in 1..=n {
            s.save_wishlist(2026, UserId::new(i), &url(i))
                .expect("save");
        }
        s
    }

    #[tokio::test]
    async fn role_holder_without_wishlist_is_still_drawn() {
        let store = registered_store(2); // members 3..=5 have no wishlist
        let dm = FakeDm::default();
        let mut rng = StdRng::seed_from_u64(21);
        run_assign(2026, &members(5), &store, &dm, &mut rng)
            .await
            .expect("ok");
        let pairs = store
            .pairs
            .lock()
            .expect("lock")
            .get(&2026)
            .cloned()
            .unwrap_or_default();
        assert_eq!(pairs.len(), 5, "draw = all role holders, wishlist optional");
        assert_eq!(dm.sent.lock().expect("lock").len(), 5);
    }

    #[tokio::test]
    async fn assign_persists_a_valid_derangement() {
        let store = registered_store(5);
        let dm = FakeDm::default();
        let mut rng = StdRng::seed_from_u64(3);
        run_assign(2026, &members(5), &store, &dm, &mut rng)
            .await
            .expect("assign ok");
        let pairs = store
            .pairs
            .lock()
            .expect("lock")
            .get(&2026)
            .cloned()
            .unwrap_or_default();
        assert_eq!(pairs.len(), 5);
        assert!(pairs.iter().all(|(g, r)| g != r));
        let givers: HashSet<_> = pairs.iter().map(|p| p.0).collect();
        let recips: HashSet<_> = pairs.iter().map(|p| p.1).collect();
        assert_eq!((givers.len(), recips.len()), (5, 5));
    }

    #[tokio::test]
    async fn assign_refuses_when_assignments_already_exist() {
        let store = registered_store(4);
        store
            .save_assignments(2026, &[(UserId::new(1), UserId::new(2))])
            .expect("seed");
        let dm = FakeDm::default();
        let mut rng = StdRng::seed_from_u64(1);
        let res = run_assign(2026, &members(4), &store, &dm, &mut rng).await;
        assert_eq!(res, Err(AssignError::AlreadyAssigned));
        assert!(
            dm.sent.lock().expect("lock").is_empty(),
            "no DMs on refusal"
        );
        assert_eq!(
            store.pairs.lock().expect("lock")[&2026].len(),
            1,
            "unchanged"
        );
    }

    #[tokio::test]
    async fn a_previous_year_does_not_block_this_year() {
        let store = registered_store(3);
        store
            .save_assignments(2025, &[(UserId::new(1), UserId::new(2))])
            .expect("seed");
        let dm = FakeDm::default();
        let mut rng = StdRng::seed_from_u64(1);
        assert!(run_assign(2026, &members(3), &store, &dm, &mut rng)
            .await
            .is_ok());
    }

    #[tokio::test]
    async fn only_registered_members_take_part() {
        let store = registered_store(3); // members 4 and 5 never registered
        let dm = FakeDm::default();
        let mut rng = StdRng::seed_from_u64(9);
        run_assign(2026, &members(5), &store, &dm, &mut rng)
            .await
            .expect("ok");
        let pairs = store
            .pairs
            .lock()
            .expect("lock")
            .get(&2026)
            .cloned()
            .unwrap_or_default();
        assert_eq!(pairs.len(), 3);
        assert!(pairs.iter().all(|(g, r)| g.get() <= 3 && r.get() <= 3));
    }

    #[tokio::test]
    async fn registered_user_who_lost_the_role_is_excluded() {
        // Users 1..=4 registered, but user 4 is no longer in the members list.
        let store = registered_store(4);
        let dm = FakeDm::default();
        let mut rng = StdRng::seed_from_u64(13);
        run_assign(2026, &members(3), &store, &dm, &mut rng)
            .await
            .expect("ok");
        let lost = UserId::new(4);
        let pairs = store
            .pairs
            .lock()
            .expect("lock")
            .get(&2026)
            .cloned()
            .unwrap_or_default();
        assert_eq!(pairs.len(), 3, "only role holders are paired");
        assert!(
            pairs.iter().all(|(g, r)| *g != lost && *r != lost),
            "lost-role user must not appear in assignments"
        );
        let sent = dm.sent.lock().expect("lock");
        assert_eq!(sent.len(), 3);
        assert!(sent.iter().all(|(u, _)| *u != lost), "lost-role user DMed");
        assert!(
            sent.iter()
                .all(|(_, t)| !t.contains("Member4Name") && !t.contains(&url(4))),
            "lost-role user leaked into a DM as a recipient"
        );
    }

    #[tokio::test]
    async fn fewer_than_two_registered_is_refused() {
        let store = registered_store(1);
        let dm = FakeDm::default();
        let mut rng = StdRng::seed_from_u64(1);
        assert_eq!(
            run_assign(2026, &members(3), &store, &dm, &mut rng).await,
            Err(AssignError::NotEnoughParticipants)
        );
    }

    #[tokio::test]
    async fn each_giver_is_dmed_recipient_name_and_wishlist() {
        let store = registered_store(4);
        let dm = FakeDm::default();
        let mut rng = StdRng::seed_from_u64(5);
        run_assign(2026, &members(4), &store, &dm, &mut rng)
            .await
            .expect("ok");
        let pairs = store
            .pairs
            .lock()
            .expect("lock")
            .get(&2026)
            .cloned()
            .unwrap_or_default();
        let sent = dm.sent.lock().expect("lock");
        assert_eq!(sent.len(), 4, "one DM per giver");
        for (giver, recipient) in pairs {
            let text = &sent
                .iter()
                .find(|(u, _)| *u == giver)
                .expect("giver DMed")
                .1;
            assert!(
                text.contains(&format!("Member{}Name", recipient.get())),
                "{text}"
            );
            assert!(text.contains(&url(recipient.get())), "{text}");
        }
    }

    #[tokio::test]
    async fn admin_reply_reveals_no_pairing() {
        let store = registered_store(5);
        let dm = FakeDm::default();
        let mut rng = StdRng::seed_from_u64(11);
        let out = run_assign(2026, &members(5), &store, &dm, &mut rng)
            .await
            .expect("ok");
        assert!(!out.admin_summary.is_empty(), "admin gets a confirmation");
        for i in 1..=5u64 {
            assert!(!out.admin_summary.contains(&url(i)), "leaks wishlist");
            assert!(
                !out.admin_summary.contains(&format!("Member{i}Name")),
                "leaks a participant name"
            );
            assert!(
                !out.admin_summary.contains(&format!("<@{i}>")),
                "success summary mentions user {i} as <@id>"
            );
            assert!(
                !out.admin_summary.contains(&format!("<@!{i}>")),
                "success summary mentions user {i} as <@!id>"
            );
        }
    }

    #[tokio::test]
    async fn dm_failures_are_reported_without_pairing_and_do_not_abort() {
        let store = registered_store(4);
        let dm = FakeDm {
            fail_for: HashSet::from([UserId::new(2)]),
            ..FakeDm::default()
        };
        let mut rng = StdRng::seed_from_u64(2);
        let out = run_assign(2026, &members(4), &store, &dm, &mut rng)
            .await
            .expect("DM failure must not fail the command");
        assert_eq!(dm.sent.lock().expect("lock").len(), 3, "others still DMed");
        assert!(out.admin_summary.contains("<@2>"), "failed giver is named");
        let pairs = store
            .pairs
            .lock()
            .expect("lock")
            .get(&2026)
            .cloned()
            .unwrap_or_default();
        let (_, recipient_of_2) = pairs.iter().find(|p| p.0 == UserId::new(2)).expect("pair");
        assert!(
            !out.admin_summary
                .contains(&format!("Member{}Name", recipient_of_2.get())),
            "summary leaks the failed giver's recipient"
        );
        assert!(!out.admin_summary.contains(&url(recipient_of_2.get())));
        let r = recipient_of_2.get();
        assert!(
            !out.admin_summary.contains(&format!("<@{r}>")),
            "failure summary mentions the recipient as <@id>"
        );
        assert!(
            !out.admin_summary.contains(&format!("<@!{r}>")),
            "failure summary mentions the recipient as <@!id>"
        );
    }
}
