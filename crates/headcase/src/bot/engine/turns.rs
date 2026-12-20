//! Asking, answering, guessing, passing, hints and giving up.

use super::{Engine, Reply};
use crate::game::Answer;
use crate::solo::judge_guess;

impl Engine {
    /// `/headcase ask <question>`.
    pub async fn ask(&self, channel: u64, user: u64, question: &str) -> Reply {
        if question.trim().is_empty() {
            return "Type a question to ask.".into();
        }
        match self.with_game(channel, |g| g.ask(user, question)) {
            Ok(posts) => {
                self.perform(posts).await;
                "Posted. Once someone answers, `/headcase guess` or `/headcase pass`.".into()
            }
            Err(e) => e.to_string(),
        }
    }

    /// An answer button or the words modal.
    pub async fn answer(&self, channel: u64, seq: u64, user: u64, answer: Answer) -> Reply {
        match self.with_game(channel, |g| g.answer(user, seq, answer)) {
            Ok(posts) => {
                self.perform(posts).await;
                "Answered.".into()
            }
            Err(e) => e.to_string(),
        }
    }

    /// `/headcase guess <name>`. The guess is judged with no lock held.
    pub async fn guess(&self, channel: u64, user: u64, text: &str) -> Reply {
        if text.trim().is_empty() {
            return "Type a name to guess.".into();
        }
        let hand = {
            let tables = super::lock(&self.tables);
            match tables.game(channel).map(|g| g.can_guess(user)) {
                Some(Ok(h)) => h,
                Some(Err(e)) => return e.to_string(),
                None => return crate::game::GameError::NoGameHere.to_string(),
            }
        };
        let correct = judge_guess(&hand, text, self.oracle.as_deref()).await;
        match self.with_game(channel, |g| g.guess(user, text, correct)) {
            Ok(posts) => {
                self.perform(posts).await;
                if correct {
                    "You got it!".into()
                } else {
                    "Not it. Your turn is over.".into()
                }
            }
            Err(e) => e.to_string(),
        }
    }

    /// `/headcase pass`.
    pub async fn pass(&self, channel: u64, user: u64) -> Reply {
        self.simple(channel, |g| g.pass(user), "Passed.").await
    }

    /// `/headcase hint` (assist mode).
    pub async fn hint(&self, channel: u64, user: u64) -> Reply {
        self.simple(channel, |g| g.hint(user), "Hint posted.").await
    }

    /// `/headcase giveup`.
    pub async fn give_up(&self, channel: u64, user: u64) -> Reply {
        self.simple(
            channel,
            |g| g.give_up(user),
            "You've stopped guessing. Your character is revealed at the end.",
        )
        .await
    }

    async fn simple(
        &self,
        channel: u64,
        f: impl FnOnce(
            &mut crate::game::Game,
        ) -> Result<Vec<crate::game::GameEvent>, crate::game::GameError>,
        ok: &str,
    ) -> Reply {
        match self.with_game(channel, f) {
            Ok(posts) => {
                self.perform(posts).await;
                ok.into()
            }
            Err(e) => e.to_string(),
        }
    }
}
