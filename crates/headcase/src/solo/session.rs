//! A solo game's state.

use crate::game::{Answer, Hand, LogEntry};

/// Why a solo action was refused. `Display` is the DM reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SoloError {
    AlreadyAsked,
    AskFirst,
    NoHintsLeft,
    Over,
}

impl std::fmt::Display for SoloError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::AlreadyAsked => {
                "You've had your question this turn. Make a guess (`guess <name>`) or say `skip`."
            }
            Self::AskFirst => "Ask a question first, then guess.",
            Self::NoHintsLeft => "That's every clue on file for this one. Time to guess!",
            Self::Over => "This game is over. Start another with `/headcase solo`.",
        })
    }
}

/// One player's solo game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoloGame {
    pub hand: Hand,
    pub turns: u32,
    pub assist: bool,
    pub solved: bool,
    pub gave_up: bool,
    /// Whether this turn's question (or hint, without an LLM) is used.
    pub asked: bool,
    pub log: Vec<LogEntry>,
}

impl SoloGame {
    pub fn new(hand: Hand) -> Self {
        Self {
            hand,
            turns: 0,
            assist: false,
            solved: false,
            gave_up: false,
            asked: false,
            log: Vec::new(),
        }
    }

    fn ensure_live(&self) -> Result<(), SoloError> {
        if self.solved || self.gave_up {
            return Err(SoloError::Over);
        }
        Ok(())
    }

    /// Use this turn's question. Assist mode allows any number of questions.
    pub fn ask(&mut self, question: &str) -> Result<(), SoloError> {
        self.ensure_live()?;
        if self.asked && !self.assist {
            return Err(SoloError::AlreadyAsked);
        }
        self.asked = true;
        self.log.push(LogEntry::Question {
            text: question.to_string(),
            answer: None,
            answered_by: None,
        });
        Ok(())
    }

    /// Record the oracle's answer to the latest question.
    pub fn record_answer(&mut self, answer: Answer) {
        if let Some(LogEntry::Question { answer: a, .. }) = self.log.last_mut() {
            *a = Some(answer);
        }
    }

    /// Check a guess is allowed now (before judging it).
    pub fn can_guess(&self) -> Result<(), SoloError> {
        self.ensure_live()?;
        if !self.asked {
            return Err(SoloError::AskFirst);
        }
        Ok(())
    }

    /// Take back an unanswered question (the oracle failed).
    pub fn unask(&mut self) {
        if matches!(
            self.log.last(),
            Some(LogEntry::Question { answer: None, .. })
        ) {
            self.log.pop();
            self.asked = false;
        }
    }

    /// Guess (after a question or hint). Ends the turn; returns whether it was right.
    pub fn guess(&mut self, text: &str, correct: bool) -> Result<bool, SoloError> {
        self.ensure_live()?;
        if !self.asked {
            return Err(SoloError::AskFirst);
        }
        self.log.push(LogEntry::Guess {
            text: text.to_string(),
            correct,
        });
        self.turns += 1;
        self.asked = false;
        self.solved = correct;
        Ok(correct)
    }

    /// Skip the guess and end the turn.
    pub fn skip(&mut self) -> Result<(), SoloError> {
        self.ensure_live()?;
        self.log.push(LogEntry::Pass);
        self.turns += 1;
        self.asked = false;
        Ok(())
    }

    /// Reveal one more clue. Counts as this turn's question.
    pub fn hint(&mut self) -> Result<String, SoloError> {
        self.ensure_live()?;
        let shown: Vec<&String> = self
            .log
            .iter()
            .filter_map(|e| {
                if let LogEntry::Hint(h) = e {
                    Some(h)
                } else {
                    None
                }
            })
            .collect();
        let hint = self
            .hand
            .character
            .clues
            .iter()
            .find(|c| **c != self.hand.opening_clue && !shown.contains(c))
            .cloned()
            .ok_or(SoloError::NoHintsLeft)?;
        self.log.push(LogEntry::Hint(hint.clone()));
        self.asked = true;
        Ok(hint)
    }

    pub fn give_up(&mut self) -> Result<(), SoloError> {
        self.ensure_live()?;
        self.gave_up = true;
        self.log.push(LogEntry::GaveUp);
        Ok(())
    }
}
