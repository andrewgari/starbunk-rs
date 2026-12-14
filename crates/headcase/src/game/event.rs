//! What happened, for the public channel and the spectator board.

use super::{Answer, UserId};

/// Final line for one player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalRow {
    pub user: UserId,
    pub name: String,
    pub character: String,
    pub deck: String,
    pub turns: u32,
    pub solved: bool,
}

/// A change to the game. Rendering decides what the channel may see and what
/// only spectators may see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameEvent {
    /// `player` is on turn. `turn` counts from 1.
    TurnStarted {
        player: UserId,
        turn: u32,
        assist: bool,
    },
    /// `player` asked about their own character. `seq` identifies the
    /// question for answer buttons.
    Asked {
        player: UserId,
        question: String,
        seq: u64,
        assist: bool,
    },
    Answered {
        player: UserId,
        answerer: UserId,
        question: String,
        answer: Answer,
    },
    Guessed {
        player: UserId,
        guess: String,
        correct: bool,
    },
    Passed {
        player: UserId,
    },
    Hinted {
        player: UserId,
        hint: String,
    },
    GaveUp {
        player: UserId,
    },
    /// `player` got theirs in `turns` turns. `assist_starts` is true the first
    /// time someone solves while others are still guessing.
    Solved {
        player: UserId,
        turns: u32,
        assist_starts: bool,
    },
    Finished {
        rows: Vec<FinalRow>,
        ended_early: bool,
    },
}
