//! One table's game state and read-only views of it.

use super::{FinalRow, GameEvent, Hand, Player, UserId};
use std::collections::HashSet;

/// Who is looking at the table, which decides what they may see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Viewer {
    /// A seated player: sees everyone's character but their own.
    Player(UserId),
    /// Anyone else: sees everything.
    Spectator,
}

/// A dealt game in one channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub host: UserId,
    pub players: Vec<Player>,
    /// Index into `players` of whoever is on turn.
    pub current: usize,
    /// The current turn's question, once asked.
    pub(super) asked: Option<u64>,
    /// Whether that question has been answered.
    pub(super) answered: bool,
    /// Sequence number for questions (answer buttons carry it).
    pub(super) seq: u64,
    pub assist: bool,
    pub finished: bool,
    /// Private spectator thread, once created.
    pub spectator_thread: Option<u64>,
    pub spectators: HashSet<UserId>,
}

impl Game {
    /// Seat `players` (in turn order) with their dealt hands.
    pub fn new(host: UserId, players: Vec<(UserId, String)>, hands: Vec<Hand>) -> Self {
        let players = players
            .into_iter()
            .zip(hands)
            .map(|((u, n), h)| Player::new(u, n, h))
            .collect();
        Self {
            host,
            players,
            current: 0,
            asked: None,
            answered: false,
            seq: 0,
            assist: false,
            finished: false,
            spectator_thread: None,
            spectators: HashSet::new(),
        }
    }

    /// The opening event: player one is on turn.
    pub fn opening(&self) -> GameEvent {
        GameEvent::TurnStarted {
            player: self.players[self.current].user,
            turn: 1,
            assist: false,
        }
    }

    pub fn player(&self, user: UserId) -> Option<&Player> {
        self.players.iter().find(|p| p.user == user)
    }

    pub(super) fn index_of(&self, user: UserId) -> Option<usize> {
        self.players.iter().position(|p| p.user == user)
    }

    pub fn is_player(&self, user: UserId) -> bool {
        self.index_of(user).is_some()
    }

    pub fn current_player(&self) -> &Player {
        &self.players[self.current]
    }

    /// Display name for a user id (players only; others fall back to a mention).
    pub fn name_of(&self, user: UserId) -> String {
        self.player(user)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("<@{user}>"))
    }

    /// The pending question's sequence number, if one is waiting for an answer.
    pub fn pending_question(&self) -> Option<u64> {
        self.asked.filter(|_| !self.answered)
    }

    /// Players whose characters `viewer` may see.
    pub fn visible_to(&self, viewer: Viewer) -> Vec<&Player> {
        self.players
            .iter()
            .filter(|p| match viewer {
                Viewer::Player(me) => p.user != me,
                Viewer::Spectator => true,
            })
            .collect()
    }

    /// Final standings: solvers first, in the order they solved, then the rest.
    pub fn final_rows(&self) -> Vec<FinalRow> {
        let mut rows: Vec<_> = self
            .players
            .iter()
            .map(|p| FinalRow {
                user: p.user,
                name: p.name.clone(),
                character: p.hand.character.name.clone(),
                deck: p.hand.deck_name.clone(),
                turns: p.turns,
                solved: p.solved,
            })
            .collect();
        rows.sort_by_key(|r| (!r.solved, r.turns));
        rows
    }
}
