//! Messages for the game channel. Never names a hidden character before the end.

use super::super::ids::Route;
use super::super::outbox::{Button, OutMsg, Style};
use super::{esc, fit};
use crate::game::{Answer, FinalRow, Game, GameEvent};

/// The message posted when the cards are dealt.
pub fn opening(game: &Game) -> OutMsg {
    let mut t = String::from(
        "**Cards dealt.** Everyone has a hidden character. `/headcase peek` shows everyone's but yours.\n\n**Opening clues**\n",
    );
    for p in &game.players {
        t.push_str(&format!(
            "- **{}** · {}\n",
            esc(&p.name),
            esc(&p.hand.opening_clue)
        ));
    }
    t.push_str("\n-# Your turn: `/headcase ask`, then `/headcase guess` or `/headcase pass`.");
    OutMsg::text(fit(t))
}

/// One-character cue for an answer, so state never rides on colour alone.
fn glyph(a: &Answer) -> &'static str {
    match a {
        Answer::Yes => "✓",
        Answer::No => "✗",
        Answer::SortOf => "~",
        Answer::NotSure => "?",
        Answer::Words(_) => "💬",
    }
}

fn name(game: &Game, user: u64) -> String {
    format!("**{}**", esc(&game.name_of(user)))
}

/// The channel message for one event, if it gets one.
pub fn public(game: &Game, channel: u64, ev: &GameEvent) -> Option<OutMsg> {
    let msg = match ev {
        GameEvent::TurnStarted {
            player,
            turn,
            assist,
        } => {
            let how = if *assist {
                "Ask anything with `/headcase ask`, or take a `/headcase hint`."
            } else {
                "`/headcase ask` a yes/no question about yourself."
            };
            OutMsg {
                text: format!("▶ **Turn {turn}** · <@{player}>, you're up. {how}"),
                buttons: vec![],
                ping: vec![*player],
            }
        }
        GameEvent::Asked {
            player,
            question,
            seq,
            assist,
        } => {
            let mut buttons: Vec<Button> = [
                (Answer::Yes, Style::Success),
                (Answer::No, Style::Danger),
                (Answer::SortOf, Style::Secondary),
                (Answer::NotSure, Style::Secondary),
            ]
            .into_iter()
            .map(|(a, style)| Button {
                label: format!("{} {a}", glyph(&a)),
                id: Route::Answer {
                    channel,
                    seq: *seq,
                    answer: a,
                }
                .encode(),
                style,
            })
            .collect();
            if *assist {
                buttons.push(Button {
                    id: Route::Words { channel, seq: *seq }.encode(),
                    label: "Answer in words…".into(),
                    style: Style::Secondary,
                });
            }
            OutMsg {
                text: format!(
                    "❓ {} asks:\n> {}\n-# Anyone but {} can answer.",
                    name(game, *player),
                    esc(question),
                    esc(&game.name_of(*player))
                ),
                buttons,
                ping: vec![],
            }
        }
        GameEvent::Answered {
            player,
            answerer,
            answer,
            ..
        } => {
            let who = esc(&game.name_of(*answerer));
            let head = match answer {
                Answer::Words(w) => format!("💬 {who} answered: *{}*", esc(w)),
                a => format!("{} **{}** — {who} answered.", glyph(a), a),
            };
            OutMsg {
                text: format!("{head}\n<@{player}>, now `/headcase guess` or `/headcase pass`."),
                buttons: vec![],
                ping: vec![*player],
            }
        }
        GameEvent::Guessed {
            player,
            guess,
            correct,
        } => OutMsg::text(format!(
            "{} {} guessed *{}*. {}",
            if *correct { "✅" } else { "✗" },
            name(game, *player),
            esc(guess),
            if *correct { "Correct." } else { "Not it." }
        )),
        GameEvent::Passed { player } => OutMsg::text(format!("⏭ {} passed.", name(game, *player))),
        GameEvent::Hinted { player, hint } => OutMsg::text(format!(
            "💡 Hint for {}: {}",
            name(game, *player),
            esc(hint)
        )),
        GameEvent::GaveUp { player } => OutMsg::text(format!(
            "🏳 {} gave up. Their character shows at the end.",
            name(game, *player)
        )),
        GameEvent::Solved {
            player,
            turns,
            assist_starts,
        } => {
            let mut t = format!(
                "🎉 {} solved it in {turns} turn{}.",
                name(game, *player),
                if *turns == 1 { "" } else { "s" }
            );
            if *assist_starts {
                t.push_str("\n**Assist mode** is on for everyone still playing: open questions, answers in words, hints.");
            }
            OutMsg::text(t)
        }
        GameEvent::Finished { rows, ended_early } => {
            OutMsg::text(fit(final_text(rows, *ended_early)))
        }
    };
    Some(msg)
}

fn final_text(rows: &[FinalRow], ended_early: bool) -> String {
    let mut t = String::from(if ended_early {
        "🏁 **Game ended early.**\n\n"
    } else {
        "🏁 **Game over.**\n\n"
    });
    for r in rows {
        let turns = format!("{} turn{}", r.turns, if r.turns == 1 { "" } else { "s" });
        let how = if r.solved {
            format!("solved in {turns}")
        } else {
            format!("not solved, {turns}")
        };
        t.push_str(&format!(
            "{} **{}** · **{}** *{}* — {how}\n",
            if r.solved { "✓" } else { "✗" },
            esc(&r.name),
            esc(&r.character),
            esc(&r.deck),
        ));
    }
    t.push_str("\n-# Too obscure? Admins can pull a character: `/headcase-admin obscure`");
    t
}
