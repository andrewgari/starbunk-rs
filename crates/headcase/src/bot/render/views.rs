//! Lobby, peek, library listings, help and solo texts.

use super::super::ids::Route;
use super::super::outbox::{Button, OutMsg, Style};
use super::{esc, fit};
use crate::catalog::{Deck, Library};
use crate::game::{Game, Hand, Lobby, Viewer};

/// The lobby message with its buttons.
pub fn lobby(lobby: &Lobby, channel: u64) -> OutMsg {
    let pool = lobby.pool.as_deref().unwrap_or("every deck");
    let mut t = format!(
        "**Headcase** — everyone can see who you are, except you.\nHost: <@{}> · Decks: {}\n\n**Players ({})**\n",
        lobby.host,
        esc(pool),
        lobby.players.len()
    );
    for (_, name) in &lobby.players {
        t.push_str(&format!("- {}\n", esc(name)));
    }
    t.push_str("\nJoin, then the host presses Start. Want to watch instead? Press Spectate once the game starts.");
    let b = |route: Route, label: &str, style| Button {
        id: route.encode(),
        label: label.into(),
        style,
    };
    OutMsg {
        text: fit(t),
        buttons: vec![
            b(Route::Join(channel), "Join", Style::Success),
            b(Route::Leave(channel), "Leave", Style::Secondary),
            b(Route::Start(channel), "Start", Style::Primary),
            b(Route::Spectate(channel), "Spectate", Style::Secondary),
        ],
        ping: vec![],
    }
}

/// What `/headcase peek` shows. Players see everyone but themselves.
pub fn peek(game: &Game, viewer: Viewer) -> String {
    let visible = game.visible_to(viewer);
    let mut t = match viewer {
        Viewer::Player(_) => {
            String::from("**Everyone else's characters** (only you can see this)\n")
        }
        Viewer::Spectator => String::from("**Every character** (only you can see this)\n"),
    };
    for p in visible {
        let status = if p.solved {
            " · solved"
        } else if p.gave_up {
            " · gave up"
        } else {
            ""
        };
        t.push_str(&format!(
            "- **{}** is **{}** ({}){status}\n  Clues: {}\n",
            esc(&p.name),
            esc(&p.hand.character.name),
            esc(&p.hand.deck_name),
            esc(&p.hand.character.clues.join("; "))
        ));
    }
    if let Viewer::Player(me) = viewer {
        if let Some(p) = game.player(me) {
            t.push_str(&format!(
                "\nYour opening clue: {}",
                esc(&p.hand.opening_clue)
            ));
        }
    }
    fit(t)
}

/// Decks and bundles, for `/headcase decks`.
pub fn library_list(lib: &Library) -> String {
    let mut t = String::from("**Decks**\n");
    for d in &lib.decks {
        let pulled = d.characters.iter().filter(|c| c.obscure).count();
        t.push_str(&format!(
            "- **{}** (`{}`): {} characters{}\n",
            esc(&d.name),
            d.id,
            d.playable().count(),
            if pulled > 0 {
                format!(", {pulled} pulled")
            } else {
                String::new()
            }
        ));
    }
    t.push_str("\n**Bundles**\n");
    for b in &lib.bundles {
        t.push_str(&format!(
            "- **{}** (`{}`): {}\n",
            esc(&b.name),
            b.id,
            b.decks.join(", ")
        ));
    }
    fit(t)
}

/// One deck's characters and clues (admin only: it spoils everything).
pub fn deck_detail(deck: &Deck) -> String {
    let mut t = format!(
        "**{}** (`{}`)\n{}\n\n",
        esc(&deck.name),
        deck.id,
        esc(&deck.blurb)
    );
    for c in &deck.characters {
        t.push_str(&format!(
            "- **{}**{}{}: {}\n",
            esc(&c.name),
            if c.aliases.is_empty() {
                String::new()
            } else {
                format!(" ({})", esc(&c.aliases.join(", ")))
            },
            if c.obscure { " · pulled" } else { "" },
            esc(&c.clues.join("; "))
        ));
    }
    fit(t)
}

/// `/headcase help`.
pub fn help() -> String {
    "**How to play Headcase**\n\
     1. `/headcase new` opens a table. Players press Join, then the host presses Start.\n\
     2. Everyone gets a hidden character and one opening clue. `/headcase peek` privately shows you everyone else's characters.\n\
     3. On your turn, `/headcase ask` one yes/no question about your own character. Anyone else answers with the buttons.\n\
     4. Then `/headcase guess` once, or `/headcase pass`.\n\
     5. Once someone gets theirs, the rest keep going in assist mode with open questions and `/headcase hint`.\n\n\
     Watching? Press Spectate (or `/headcase spectate`) to join a private thread that shows every character and guess live.\n\
     Playing alone? `/headcase solo` plays in your DMs."
        .to_string()
}

/// First DM of a solo game.
pub fn solo_opening(hand: &Hand, llm: bool) -> String {
    let how = if llm {
        "Ask me yes/no questions about your character, one per turn, then `guess <name>` or `skip`."
    } else {
        "No LLM is set up, so solo runs on hints: say `hint` for one more clue each turn, then `guess <name>` or `skip`."
    };
    format!(
        "**Headcase solo.** You've been dealt a character from **{}**.\nOpening clue: {}\n\n{how}\nSay `help` for commands.",
        esc(&hand.deck_name),
        esc(&hand.opening_clue)
    )
}

/// Commands in a solo game.
pub fn solo_help() -> String {
    "Ask a question in plain words. Then `guess <name>` or `skip`.\n\
     `stuck` switches to assist mode (open questions, as many as you like). `hint` reveals another clue. `give up` ends the game."
        .to_string()
}

/// Shown when a solo game ends.
pub fn solo_reveal(hand: &Hand, turns: u32, solved: bool) -> String {
    if solved {
        format!(
            "🎉 Yes! You're **{}**. Solved in {turns} turn{}.",
            esc(&hand.character.name),
            if turns == 1 { "" } else { "s" }
        )
    } else {
        format!(
            "You were **{}** ({}). Better luck next time!",
            esc(&hand.character.name),
            esc(&hand.deck_name)
        )
    }
}
