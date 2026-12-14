//! Solo games in DMs.

use super::{lock, Engine, Reply};
use crate::bot::render;
use crate::game::deal;
use crate::solo::{judge_guess, parse_input, SoloError, SoloGame, SoloInput};

impl Engine {
    /// `/headcase solo [pool]`: deal one character and DM the opening clue.
    #[tracing::instrument(skip(self))]
    pub async fn solo_start(&self, user: u64, pool: Option<String>) -> Reply {
        let lib = self.librarian.snapshot().await;
        let Some(decks) = lib.resolve_pool(pool.as_deref()) else {
            return "I couldn't find that bundle or deck. `/headcase decks` lists them.".into();
        };
        let hand = {
            let mut rng = lock(&self.rng);
            match deal(&lib, &decks, 1, &mut *rng) {
                Some(mut h) => h.remove(0),
                None => return "Those decks have no characters to deal.".into(),
            }
        };
        let text = render::solo_opening(&hand, self.oracle.is_some());
        lock(&self.solos).insert(user, SoloGame::new(hand));
        match self.outbox.dm(user, &text).await {
            Ok(()) => "Check your DMs!".into(),
            Err(e) => {
                tracing::warn!(bot = "headcase", err = %e, "couldn't DM solo player");
                lock(&self.solos).remove(&user);
                "I couldn't DM you. Allow direct messages from this server's members and try again."
                    .into()
            }
        }
    }

    /// A DM from a player. Returns the reply to DM back.
    #[tracing::instrument(skip(self, text))]
    pub async fn solo_message(&self, user: u64, text: &str) -> Reply {
        if !lock(&self.solos).contains_key(&user) {
            return "You're not in a solo game. Start one with `/headcase solo` in a server."
                .into();
        }
        match parse_input(text) {
            SoloInput::Help => render::solo_help(),
            SoloInput::Question(q) => self.solo_question(user, &q).await,
            SoloInput::Guess(g) => self.solo_guess(user, &g).await,
            SoloInput::Skip => self.solo_edit(user, |s| s.skip().map(|_| "Skipped. Ask your next question.".into())),
            SoloInput::Assist => self.solo_edit(user, |s| {
                s.assist = true;
                Ok("Assist mode is on: ask anything, as many questions as you like. `hint` still works.".into())
            }),
            SoloInput::Hint => self.solo_edit(user, |s| s.hint().map(|h| format!("Another clue: {h}\nNow guess, or `skip`."))),
            SoloInput::GiveUp => {
                let game = lock(&self.solos).remove(&user);
                match game {
                    Some(g) => render::solo_reveal(&g.hand, g.turns, false),
                    None => SoloError::Over.to_string(),
                }
            }
        }
    }

    fn solo_edit(
        &self,
        user: u64,
        f: impl FnOnce(&mut SoloGame) -> Result<String, SoloError>,
    ) -> Reply {
        let mut solos = lock(&self.solos);
        match solos.get_mut(&user) {
            Some(g) => f(g).unwrap_or_else(|e| e.to_string()),
            None => SoloError::Over.to_string(),
        }
    }

    async fn solo_question(&self, user: u64, question: &str) -> Reply {
        let Some(oracle) = self.oracle.clone() else {
            return "No LLM is set up, so I can't answer questions. Say `hint` for another clue."
                .into();
        };
        let (hand, assist) = {
            let mut solos = lock(&self.solos);
            let Some(g) = solos.get_mut(&user) else {
                return SoloError::Over.to_string();
            };
            if let Err(e) = g.ask(question) {
                return e.to_string();
            }
            (g.hand.clone(), g.assist)
        };
        match oracle.answer(&hand, question, assist).await {
            Ok(answer) => {
                let text = answer.to_string();
                if let Some(g) = lock(&self.solos).get_mut(&user) {
                    g.record_answer(answer);
                }
                if assist {
                    text
                } else {
                    format!("{text}. Now guess (`guess <name>`) or `skip`.")
                }
            }
            Err(e) => {
                tracing::warn!(bot = "headcase", err = %e, "solo oracle failed");
                if let Some(g) = lock(&self.solos).get_mut(&user) {
                    g.unask();
                }
                "I couldn't answer that one. Try rewording it.".into()
            }
        }
    }

    async fn solo_guess(&self, user: u64, guess: &str) -> Reply {
        let hand = {
            let solos = lock(&self.solos);
            let Some(g) = solos.get(&user) else {
                return SoloError::Over.to_string();
            };
            if let Err(e) = g.can_guess() {
                return e.to_string();
            }
            g.hand.clone()
        };
        let correct = judge_guess(&hand, guess, self.oracle.as_deref()).await;
        let mut solos = lock(&self.solos);
        let Some(g) = solos.get_mut(&user) else {
            return SoloError::Over.to_string();
        };
        match g.guess(guess, correct) {
            Ok(true) => {
                let turns = g.turns;
                solos.remove(&user);
                render::solo_reveal(&hand, turns, true)
            }
            Ok(false) => "Not quite. Ask your next question.".into(),
            Err(e) => e.to_string(),
        }
    }
}
