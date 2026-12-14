//! Turn actions. Each returns the events to post, in order.

use super::{Answer, Game, GameError, GameEvent, LogEntry, UserId};

impl Game {
    fn ensure_on_turn(&self, user: UserId) -> Result<(), GameError> {
        if self.finished {
            return Err(GameError::Finished);
        }
        if !self.is_player(user) {
            return Err(GameError::NotInGame);
        }
        if self.current_player().user != user {
            return Err(GameError::NotYourTurn);
        }
        Ok(())
    }

    /// The player on turn asks one question about their own character.
    pub fn ask(&mut self, user: UserId, question: &str) -> Result<Vec<GameEvent>, GameError> {
        self.ensure_on_turn(user)?;
        if self.asked.is_some() {
            return Err(GameError::AlreadyAsked);
        }
        self.seq += 1;
        self.asked = Some(self.seq);
        self.answered = false;
        let question = question.trim().to_string();
        self.players[self.current].log.push(LogEntry::Question {
            text: question.clone(),
            answer: None,
            answered_by: None,
        });
        Ok(vec![GameEvent::Asked {
            player: user,
            question,
            seq: self.seq,
            assist: self.assist,
        }])
    }

    /// Anyone but the asker answers the pending question `seq`.
    pub fn answer(
        &mut self,
        answerer: UserId,
        seq: u64,
        answer: Answer,
    ) -> Result<Vec<GameEvent>, GameError> {
        if self.finished {
            return Err(GameError::Finished);
        }
        let pending = self
            .pending_question()
            .ok_or(GameError::NoQuestionToAnswer)?;
        if pending != seq {
            return Err(GameError::StaleButton);
        }
        let asker = self.current_player().user;
        if answerer == asker {
            return Err(GameError::CantAnswerOwnQuestion);
        }
        self.answered = true;
        let p = &mut self.players[self.current];
        let mut question = String::new();
        if let Some(LogEntry::Question {
            text,
            answer: a,
            answered_by,
        }) = p.log.last_mut()
        {
            *a = Some(answer.clone());
            *answered_by = Some(answerer);
            question = text.clone();
        }
        Ok(vec![GameEvent::Answered {
            player: asker,
            answerer,
            question,
            answer,
        }])
    }

    /// Check that `user` may guess now, and return their hand for judging.
    /// The caller judges without the lock held, then calls [`Game::guess`].
    pub fn can_guess(&self, user: UserId) -> Result<super::Hand, GameError> {
        self.ensure_on_turn(user)?;
        if self.asked.is_none() {
            return Err(GameError::AskFirst);
        }
        if !self.answered {
            return Err(GameError::WaitForAnswer);
        }
        Ok(self.current_player().hand.clone())
    }

    /// The player on turn guesses. `correct` comes from the caller's judge
    /// (local match, optionally confirmed by an LLM). Ends the turn.
    pub fn guess(
        &mut self,
        user: UserId,
        text: &str,
        correct: bool,
    ) -> Result<Vec<GameEvent>, GameError> {
        self.ensure_on_turn(user)?;
        if self.asked.is_none() {
            return Err(GameError::AskFirst);
        }
        if !self.answered {
            return Err(GameError::WaitForAnswer);
        }
        let i = self.current;
        let p = &mut self.players[i];
        p.log.push(LogEntry::Guess {
            text: text.trim().to_string(),
            correct,
        });
        p.turns += 1;
        let mut events = vec![GameEvent::Guessed {
            player: user,
            guess: text.trim().to_string(),
            correct,
        }];
        if correct {
            p.solved = true;
            let turns = p.turns;
            let others = self.players.iter().any(|q| q.active());
            let assist_starts = others && !self.assist;
            self.assist |= others;
            events.push(GameEvent::Solved {
                player: user,
                turns,
                assist_starts,
            });
        }
        events.extend(self.advance());
        Ok(events)
    }

    /// The player on turn skips their guess. Ends the turn.
    pub fn pass(&mut self, user: UserId) -> Result<Vec<GameEvent>, GameError> {
        self.ensure_on_turn(user)?;
        let p = &mut self.players[self.current];
        p.log.push(LogEntry::Pass);
        p.turns += 1;
        let mut events = vec![GameEvent::Passed { player: user }];
        events.extend(self.advance());
        Ok(events)
    }

    /// In assist mode, the player on turn gets one more true clue.
    pub fn hint(&mut self, user: UserId) -> Result<Vec<GameEvent>, GameError> {
        self.ensure_on_turn(user)?;
        if !self.assist {
            return Err(GameError::AssistOnly);
        }
        let p = &mut self.players[self.current];
        let hint = p.next_hint().ok_or(GameError::NoHintsLeft)?;
        p.log.push(LogEntry::Hint(hint.clone()));
        Ok(vec![GameEvent::Hinted { player: user, hint }])
    }

    /// A player stops guessing. Their character is revealed when the game ends.
    pub fn give_up(&mut self, user: UserId) -> Result<Vec<GameEvent>, GameError> {
        if self.finished {
            return Err(GameError::Finished);
        }
        let i = self.index_of(user).ok_or(GameError::NotInGame)?;
        if !self.players[i].active() {
            return Err(GameError::Finished);
        }
        self.players[i].gave_up = true;
        self.players[i].log.push(LogEntry::GaveUp);
        let mut events = vec![GameEvent::GaveUp { player: user }];
        if i == self.current {
            events.extend(self.advance());
        } else if !self.players.iter().any(|p| p.active()) {
            events.extend(self.finish(false));
        }
        Ok(events)
    }

    /// End the game now (host or admin).
    pub fn end(&mut self) -> Vec<GameEvent> {
        if self.finished {
            return Vec::new();
        }
        self.finish(true)
    }

    fn finish(&mut self, ended_early: bool) -> Vec<GameEvent> {
        self.finished = true;
        vec![GameEvent::Finished {
            rows: self.final_rows(),
            ended_early,
        }]
    }

    /// Move to the next active player, or finish when nobody is left.
    fn advance(&mut self) -> Vec<GameEvent> {
        self.asked = None;
        self.answered = false;
        let n = self.players.len();
        let next = (1..=n)
            .map(|k| (self.current + k) % n)
            .find(|&i| self.players[i].active());
        match next {
            None => self.finish(false),
            Some(i) => {
                self.current = i;
                let p = &self.players[i];
                vec![GameEvent::TurnStarted {
                    player: p.user,
                    turn: p.turns + 1,
                    assist: self.assist,
                }]
            }
        }
    }
}
