//! A seated player and their history.

use super::{Answer, Hand, UserId};

/// One line in a player's history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogEntry {
    Question {
        text: String,
        answer: Option<Answer>,
        answered_by: Option<UserId>,
    },
    Guess {
        text: String,
        correct: bool,
    },
    Pass,
    Hint(String),
    GaveUp,
}

/// A player at the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    pub user: UserId,
    pub name: String,
    pub hand: Hand,
    /// Completed turns (a turn ends with a guess or a pass).
    pub turns: u32,
    pub solved: bool,
    pub gave_up: bool,
    pub log: Vec<LogEntry>,
}

impl Player {
    pub fn new(user: UserId, name: String, hand: Hand) -> Self {
        Self {
            user,
            name,
            hand,
            turns: 0,
            solved: false,
            gave_up: false,
            log: Vec::new(),
        }
    }

    /// Still guessing.
    pub fn active(&self) -> bool {
        !self.solved && !self.gave_up
    }

    /// The next clue not yet shown (not the opening clue, not already hinted).
    pub fn next_hint(&self) -> Option<String> {
        let shown: Vec<&String> = self
            .log
            .iter()
            .filter_map(|e| match e {
                LogEntry::Hint(h) => Some(h),
                _ => None,
            })
            .collect();
        self.hand
            .character
            .clues
            .iter()
            .find(|c| **c != self.hand.opening_clue && !shown.contains(c))
            .cloned()
    }
}
