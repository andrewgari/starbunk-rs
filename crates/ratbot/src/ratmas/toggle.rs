//! Role toggle / leave / rejoin decision logic (pure + a `RoleApi` seam).

use super::copy;
use async_trait::async_trait;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Toggle,
    Leave,
    Rejoin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Scheduled,
    SignupOpen,
    SignupClosed,
    Assigned,
    Revealed,
}

impl Phase {
    /// Lockout: SignupClosed and Assigned refuse role removal.
    pub fn is_locked(self) -> bool {
        matches!(self, Phase::SignupClosed | Phase::Assigned)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Add,
    Remove,
    /// Rejoin when already holding the role: report ADDED, no API call.
    AlreadyIn,
    /// Leave when not holding the role: report REMOVED, no API call.
    AlreadyOut,
    Say(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    pub custom_id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub content: String,
    pub buttons: Vec<Button>,
}

/// Discord role mutations for the invoking member.
#[async_trait]
pub trait RoleApi: Send + Sync {
    async fn add_role(&self) -> Result<(), String>;
    async fn remove_role(&self) -> Result<(), String>;
    /// Extra context for the ERROR log (e.g. bot top-role position).
    async fn diagnostics(&self) -> String {
        String::new()
    }
}

pub fn custom_id(intent: Intent, year: i32) -> String {
    let prefix = match intent {
        Intent::Toggle => "ratmas_toggle",
        Intent::Leave => "ratmas_leave",
        Intent::Rejoin => "ratmas_rejoin",
    };
    format!("{prefix}:{year}")
}

pub fn parse_custom_id(id: &str) -> Option<(Intent, i32)> {
    let (prefix, year) = id.split_once(':')?;
    let intent = match prefix {
        "ratmas_toggle" => Intent::Toggle,
        "ratmas_leave" => Intent::Leave,
        "ratmas_rejoin" => Intent::Rejoin,
        _ => return None,
    };
    Some((intent, year.parse().ok()?))
}

pub fn decide(intent: Intent, has_role: bool, phase: Phase) -> Decision {
    let wants_leave = match intent {
        Intent::Leave => true,
        Intent::Rejoin => false,
        Intent::Toggle => has_role,
    };
    if wants_leave {
        if !has_role {
            return Decision::AlreadyOut;
        }
        if phase.is_locked() {
            return Decision::Say(copy::LOCKED);
        }
        return Decision::Remove;
    }
    // Joining: only while sign-ups are open.
    if phase != Phase::SignupOpen {
        return Decision::Say(copy::CLOSED);
    }
    if has_role {
        Decision::AlreadyIn
    } else {
        Decision::Add
    }
}

/// Run one toggle/leave/rejoin click end to end.
pub async fn handle(
    intent: Intent,
    click_year: i32,
    current_year: i32,
    role_id: u64,
    has_role: bool,
    phase: Phase,
    api: &dyn RoleApi,
) -> Reply {
    let plain = |content: &str| Reply {
        content: content.to_string(),
        buttons: Vec::new(),
    };
    if click_year != current_year {
        return plain(copy::ENDED);
    }
    let added = Reply {
        content: copy::ADDED.to_string(),
        buttons: vec![
            Button {
                custom_id: custom_id(Intent::Leave, click_year),
                label: copy::BUTTON_LEAVE.to_string(),
            },
            Button {
                custom_id: super::interaction::wishlist_custom_id(click_year),
                label: copy::BUTTON_WISHLIST.to_string(),
            },
        ],
    };
    let removed = Reply {
        content: copy::REMOVED.to_string(),
        buttons: vec![Button {
            custom_id: custom_id(Intent::Rejoin, click_year),
            label: copy::BUTTON_REJOIN.to_string(),
        }],
    };
    let (result, ok) = match decide(intent, has_role, phase) {
        Decision::Say(text) => return plain(text),
        Decision::AlreadyIn => return added,
        Decision::AlreadyOut => return removed,
        Decision::Add => (api.add_role().await, added),
        Decision::Remove => (api.remove_role().await, removed),
    };
    match result {
        Ok(()) => ok,
        Err(e) => {
            let diagnostics = api.diagnostics().await;
            tracing::error!(
                bot = "ratbot",
                role_id,
                year = click_year,
                err = %e,
                diagnostics = %diagnostics,
                "ratmas role update failed"
            );
            plain(copy::ROLE_FAILED)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeApi {
        calls: Mutex<Vec<&'static str>>,
        fail: bool,
    }
    #[async_trait]
    impl RoleApi for FakeApi {
        async fn add_role(&self) -> Result<(), String> {
            self.calls.lock().expect("lock").push("add");
            if self.fail {
                Err("403 Missing Permissions".into())
            } else {
                Ok(())
            }
        }
        async fn remove_role(&self) -> Result<(), String> {
            self.calls.lock().expect("lock").push("remove");
            if self.fail {
                Err("403 Missing Permissions".into())
            } else {
                Ok(())
            }
        }
    }
    impl FakeApi {
        fn calls(&self) -> Vec<&'static str> {
            self.calls.lock().expect("lock").clone()
        }
    }

    async fn run(intent: Intent, has: bool, phase: Phase, api: &FakeApi) -> Reply {
        handle(intent, 2026, 2026, 99, has, phase, api).await
    }

    #[test]
    fn custom_ids_round_trip_and_carry_year() {
        for i in [Intent::Toggle, Intent::Leave, Intent::Rejoin] {
            assert_eq!(parse_custom_id(&custom_id(i, 2026)), Some((i, 2026)));
        }
        assert_eq!(custom_id(Intent::Toggle, 2026), "ratmas_toggle:2026");
        assert_eq!(custom_id(Intent::Leave, 2026), "ratmas_leave:2026");
        assert_eq!(custom_id(Intent::Rejoin, 2026), "ratmas_rejoin:2026");
        assert_eq!(parse_custom_id("ratmas_wishlist:2026"), None);
        assert_eq!(parse_custom_id("ratmas_toggle:x"), None);
    }

    #[test]
    fn toggle_open_decides_from_current_role() {
        assert_eq!(
            decide(Intent::Toggle, false, Phase::SignupOpen),
            Decision::Add
        );
        assert_eq!(
            decide(Intent::Toggle, true, Phase::SignupOpen),
            Decision::Remove
        );
    }

    #[test]
    fn lockout_refuses_removal_without_change() {
        for p in [Phase::SignupClosed, Phase::Assigned] {
            assert_eq!(decide(Intent::Toggle, true, p), Decision::Say(copy::LOCKED));
            assert_eq!(
                decide(Intent::Toggle, false, p),
                Decision::Say(copy::CLOSED)
            );
            assert_eq!(decide(Intent::Leave, true, p), Decision::Say(copy::LOCKED));
            assert_eq!(
                decide(Intent::Rejoin, false, p),
                Decision::Say(copy::CLOSED)
            );
        }
    }

    #[test]
    fn revealed_allows_leaving_but_not_joining() {
        assert_eq!(
            decide(Intent::Toggle, true, Phase::Revealed),
            Decision::Remove
        );
        assert_eq!(
            decide(Intent::Leave, true, Phase::Revealed),
            Decision::Remove
        );
        assert_eq!(
            decide(Intent::Toggle, false, Phase::Revealed),
            Decision::Say(copy::CLOSED)
        );
        assert_eq!(
            decide(Intent::Rejoin, false, Phase::Revealed),
            Decision::Say(copy::CLOSED)
        );
    }

    #[test]
    fn leave_and_rejoin_are_idempotent() {
        assert_eq!(
            decide(Intent::Leave, false, Phase::SignupOpen),
            Decision::AlreadyOut
        );
        assert_eq!(
            decide(Intent::Rejoin, true, Phase::SignupOpen),
            Decision::AlreadyIn
        );
        assert_eq!(
            decide(Intent::Leave, true, Phase::SignupOpen),
            Decision::Remove
        );
        assert_eq!(
            decide(Intent::Rejoin, false, Phase::SignupOpen),
            Decision::Add
        );
    }

    #[tokio::test]
    async fn add_reports_action_and_offers_leave_and_wishlist() {
        let api = FakeApi::default();
        let r = run(Intent::Toggle, false, Phase::SignupOpen, &api).await;
        assert_eq!(api.calls(), vec!["add"]);
        assert_eq!(r.content, copy::ADDED);
        let ids: Vec<_> = r.buttons.iter().map(|b| b.custom_id.as_str()).collect();
        assert_eq!(ids, vec!["ratmas_leave:2026", "ratmas_wishlist:2026"]);
    }

    #[tokio::test]
    async fn remove_reports_action_and_offers_rejoin() {
        let api = FakeApi::default();
        let r = run(Intent::Toggle, true, Phase::SignupOpen, &api).await;
        assert_eq!(api.calls(), vec!["remove"]);
        assert_eq!(r.content, copy::REMOVED);
        let ids: Vec<_> = r.buttons.iter().map(|b| b.custom_id.as_str()).collect();
        assert_eq!(ids, vec!["ratmas_rejoin:2026"]);
    }

    #[tokio::test]
    async fn idempotent_clicks_make_no_api_call() {
        let api = FakeApi::default();
        let r = run(Intent::Leave, false, Phase::SignupOpen, &api).await;
        assert_eq!(r.content, copy::REMOVED);
        let r = run(Intent::Rejoin, true, Phase::SignupOpen, &api).await;
        assert_eq!(r.content, copy::ADDED);
        assert!(api.calls().is_empty());
    }

    #[tokio::test]
    async fn role_failure_replies_role_failed_without_buttons() {
        let api = FakeApi {
            fail: true,
            ..FakeApi::default()
        };
        let r = run(Intent::Toggle, false, Phase::SignupOpen, &api).await;
        assert_eq!(r.content, copy::ROLE_FAILED);
        assert!(r.buttons.is_empty());
    }

    #[tokio::test]
    async fn stale_year_replies_ended_and_does_nothing() {
        let api = FakeApi::default();
        let r = handle(
            Intent::Toggle,
            2025,
            2026,
            99,
            false,
            Phase::SignupOpen,
            &api,
        )
        .await;
        assert_eq!(r.content, copy::ENDED);
        assert!(api.calls().is_empty());
    }

    #[tokio::test]
    async fn locked_click_changes_nothing() {
        let api = FakeApi::default();
        let r = run(Intent::Toggle, true, Phase::SignupClosed, &api).await;
        assert_eq!(r.content, copy::LOCKED);
        assert!(api.calls().is_empty());
    }
}
