//! Messages for the game channel. Never names a hidden character before the end.

use super::super::ids::Route;
use super::super::outbox::{Button, OutMsg, Style};
use super::{esc, fit};
use crate::game::{Answer, FinalRow, Game, GameEvent};

/// The message posted when the cards are dealt.
pub fn opening(game: &Game) -> OutMsg {
    let mut t = String::from(
        "**Headcase is on!** Everyone has a hidden character. Use `/headcase peek` to see everyone else's.\n\n**Opening clues**\n",
    );
    for p in &game.players {
        t.push_str(&format!(
            "- {}: {}\n",
            esc(&p.name),
            esc(&p.hand.opening_clue)
        ));
    }
    t.push_str("\nOn your turn, ask one yes/no question with `/headcase ask`, then `/headcase guess` or `/headcase pass`.");
    OutMsg::text(fit(t))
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
                "Assist mode: open questions are fine, and `/headcase hint` gets you another clue."
            } else {
                "Ask one yes/no question with `/headcase ask`."
            };
            OutMsg {
                text: format!("<@{player}>, you're up (turn {turn}). {how}"),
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
                label: a.to_string(),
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
                    label: "Answer in words".into(),
                    style: Style::Primary,
                });
            }
            OutMsg {
                text: format!(
                    "{} asks: *{}*\nAnyone but {} can answer.",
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
        } => OutMsg::text(format!(
            "{} answered {}: **{}**",
            name(game, *answerer),
            esc(&game.name_of(*player)),
            esc(&answer.to_string())
        )),
        GameEvent::Guessed {
            player,
            guess,
            correct,
        } => OutMsg::text(format!(
            "{} guessed *{}*. {}",
            name(game, *player),
            esc(guess),
            if *correct {
                "That's right!"
            } else {
                "Not quite."
            }
        )),
        GameEvent::Passed { player } => OutMsg::text(format!("{} passed.", name(game, *player))),
        GameEvent::Hinted { player, hint } => {
            OutMsg::text(format!("Hint for {}: {}", name(game, *player), esc(hint)))
        }
        GameEvent::GaveUp { player } => OutMsg::text(format!(
            "{} gave up. Their character is revealed at the end.",
            name(game, *player)
        )),
        GameEvent::Solved {
            player,
            turns,
            assist_starts,
        } => {
            let mut t = format!(
                "🎉 {} got it in {turns} turn{}!",
                name(game, *player),
                if *turns == 1 { "" } else { "s" }
            );
            if *assist_starts {
                t.push_str(" Everyone else keeps going in **assist mode**: open questions, worded answers and hints.");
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
        "**Game ended.**\n"
    } else {
        "**Game over!**\n"
    });
    for r in rows {
        let how = if r.solved {
            format!("got it in {}", r.turns)
        } else {
            format!("didn't get it after {}", r.turns)
        };
        t.push_str(&format!(
            "- {} was **{}** ({}): {how} turn{}\n",
            esc(&r.name),
            esc(&r.character),
            esc(&r.deck),
            if r.turns == 1 { "" } else { "s" }
        ));
    }
    t.push_str("\nToo obscure? An admin can pull a character with `/headcase-admin obscure`.");
    t
}
