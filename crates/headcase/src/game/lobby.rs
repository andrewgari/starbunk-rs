//! A game waiting for players.

use super::{GameError, UserId};

/// Most players at one table (bounded by Discord's 25-field embed limit and
/// by sanity).
pub const MAX_PLAYERS: usize = 8;

/// Players gathering before the deal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lobby {
    pub host: UserId,
    /// Bundle or deck name the host picked; `None` = every deck.
    pub pool: Option<String>,
    /// `(user, display name)` in join order.
    pub players: Vec<(UserId, String)>,
    /// The lobby message, so it can be updated.
    pub message: Option<u64>,
    /// People who asked to spectate before the deal.
    pub spectators: Vec<UserId>,
}

impl Lobby {
    /// A new lobby; the host is seated automatically.
    pub fn new(host: UserId, host_name: String, pool: Option<String>) -> Self {
        Self {
            host,
            pool,
            players: vec![(host, host_name)],
            message: None,
            spectators: Vec::new(),
        }
    }

    pub fn contains(&self, user: UserId) -> bool {
        self.players.iter().any(|(u, _)| *u == user)
    }

    pub fn join(&mut self, user: UserId, name: String) -> Result<(), GameError> {
        if self.contains(user) {
            return Err(GameError::AlreadyJoined);
        }
        if self.players.len() >= MAX_PLAYERS {
            return Err(GameError::LobbyFull);
        }
        self.players.push((user, name));
        self.spectators.retain(|s| *s != user);
        Ok(())
    }

    /// Leave the lobby. Returns `true` if the lobby is now empty. If the host
    /// leaves, the next player becomes host.
    pub fn leave(&mut self, user: UserId) -> Result<bool, GameError> {
        if !self.contains(user) {
            return Err(GameError::NotInGame);
        }
        self.players.retain(|(u, _)| *u != user);
        if let Some((next, _)) = self.players.first() {
            if self.host == user {
                self.host = *next;
            }
        }
        Ok(self.players.is_empty())
    }

    /// Watch instead of play. Players can't spectate.
    pub fn spectate(&mut self, user: UserId) -> Result<(), GameError> {
        if self.contains(user) {
            return Err(GameError::PlayersCantSpectate);
        }
        if !self.spectators.contains(&user) {
            self.spectators.push(user);
        }
        Ok(())
    }

    pub fn ensure_can_start(&self, user: UserId) -> Result<(), GameError> {
        if user != self.host {
            return Err(GameError::NotHost);
        }
        if self.players.len() < 2 {
            return Err(GameError::NotEnoughPlayers);
        }
        Ok(())
    }
}
