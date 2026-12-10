//! User-facing Ratmas strings (designer's final copy, spec rev 3.1).

pub const SIGNUP_LINE: &str =
    "Have @ratmas? You're in. Not this year? Click the button to drop it.";
pub const BUTTON_TOGGLE: &str = "🐀 Join / Leave Ratmas";
pub const BUTTON_CLOSED: &str = "🔒 Locked in";
pub const BUTTON_LEAVE: &str = "Leave";
pub const BUTTON_REJOIN: &str = "Rejoin";
pub const BUTTON_WISHLIST: &str = "🎁 Add wishlist";
pub const LOCKED: &str = "Ratmas is underway, you're locked in until the reveal.";
pub const ADDED: &str = "You're in. @ratmas added.";
pub const REMOVED: &str = "You're out. @ratmas removed.";
pub const NOT_SET_UP: &str = "Ratmas isn't set up yet.";
pub const ROLE_FAILED: &str = "Couldn't update your role. Please let a mod know.";
pub const CLOSED: &str = "Sign-ups are closed. The list is locked.";
pub const ENDED: &str = "This Ratmas has ended.";
pub const REVEAL_LEAVE: &str = "Done for the year? Drop @ratmas";
pub const RELAY_FOOTER: &str = "Relayed by Ratbot · mods can see this log";

/// Live count line under the signup post.
pub fn signup_count(n: usize) -> String {
    format!("{n} rats are in")
}
