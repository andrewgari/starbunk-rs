//! Messages for the private spectator thread. Uses display names only, never
//! `<@id>` mentions (a mention would add that player to the thread).

use super::{esc, fit};
use crate::game::{Game, GameEvent};

fn who(game: &Game, user: u64) -> String {
    match game.player(user) {
        Some(p) => format!("**{}** ({})", esc(&p.name), esc(&p.hand.character.name)),
        None => "someone".to_string(),
    }
}

fn plain(game: &Game, user: u64) -> String {
    match game.player(user) {
        Some(p) => format!("**{}**", esc(&p.name)),
        None => "a spectator".to_string(),
    }
}

/// The board posted when the thread opens: every character and clue.
pub fn board(game: &Game) -> String {
    let mut t = String::from(
        "**SPECTATOR BOARD** · players can't see this thread. Keep spoilers out of the main channel.\n\n",
    );
    for p in &game.players {
        t.push_str(&format!(
            "**{}** is **{}** · {}\n> Opening: {}\n> More: {}\n",
            esc(&p.name),
            esc(&p.hand.character.name),
            esc(&p.hand.deck_name),
            esc(&p.hand.opening_clue),
            esc(&p
                .hand
                .character
                .clues
                .iter()
                .filter(|c| **c != p.hand.opening_clue)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ")),
        ));
    }
    fit(t)
}

/// The spectator thread's line for one event.
pub fn spectator(game: &Game, ev: &GameEvent) -> Option<String> {
    let t = match ev {
        GameEvent::TurnStarted {
            player,
            turn,
            assist,
        } => format!(
            "▶ **Turn {turn}** · {}{}",
            who(game, *player),
            if *assist { " · assist" } else { "" }
        ),
        GameEvent::Asked {
            player, question, ..
        } => format!("❓ {} asks: *{}*", who(game, *player), esc(question)),
        GameEvent::Answered {
            answerer, answer, ..
        } => {
            format!(
                "↳ {} answered **{}**",
                plain(game, *answerer),
                esc(&answer.to_string())
            )
        }
        GameEvent::Guessed {
            player,
            guess,
            correct,
        } => {
            if *correct {
                format!("✅ {} guessed *{}*: right.", who(game, *player), esc(guess))
            } else {
                format!("✗ {} guessed *{}*: wrong.", who(game, *player), esc(guess))
            }
        }
        GameEvent::Passed { player } => format!("⏭ {} passed.", who(game, *player)),
        GameEvent::Hinted { player, hint } => {
            format!("💡 Hint for {}: {}", who(game, *player), esc(hint))
        }
        GameEvent::GaveUp { player } => format!("🏳 {} gave up.", who(game, *player)),
        GameEvent::Solved { player, turns, .. } => {
            format!(
                "🎉 {} solved it in {turns} turn{}.",
                who(game, *player),
                if *turns == 1 { "" } else { "s" }
            )
        }
        GameEvent::Finished { .. } => "🏁 Game over. Closing this thread.".to_string(),
    };
    Some(t)
}
