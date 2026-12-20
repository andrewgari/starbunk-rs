//! Pure text builders. Nothing here does I/O.
//!
//! **Spoiler rule:** [`public`] output goes to the game channel, which the
//! players read, so it never names a hidden character until the game ends.
//! [`spectator`] output goes to the private spectator thread and never
//! contains `<@id>` mention syntax, because mentioning a user in a private
//! thread adds them to it.

mod public;
mod spectator;
mod views;

pub use public::{opening, public};
pub use spectator::{board, spectator};
pub use views::{
    deck_detail, help, in_play, library_list, lobby, peek, solo_help, solo_opening, solo_reveal,
};

/// Discord's message length limit, with a little headroom.
pub const MAX_LEN: usize = 1900;

/// Trim `text` to fit in one Discord message.
pub fn fit(text: String) -> String {
    if text.chars().count() <= MAX_LEN {
        return text;
    }
    let mut out: String = text.chars().take(MAX_LEN - 2).collect();
    out.push_str("\n…");
    out
}

/// Escape Discord markdown in user-supplied text.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '*' | '_' | '`' | '~' | '|' | '>' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
