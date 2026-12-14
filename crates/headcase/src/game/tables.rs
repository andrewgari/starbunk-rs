//! Every open table, keyed by channel. Synchronous: hold it behind a lock and
//! never across an `.await`.

use super::{deal, ChannelId, Game, GameError, GameEvent, Lobby, UserId};
use crate::catalog::Library;
use rand::Rng;
use std::collections::HashMap;
use std::time::Duration;
use tokio::time::Instant;

/// A channel's table: gathering players, or playing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Table {
    Lobby(Lobby),
    Game(Game),
}

#[derive(Debug)]
struct Entry {
    table: Table,
    touched: Instant,
}

/// All tables.
#[derive(Debug, Default)]
pub struct Tables {
    by_channel: HashMap<ChannelId, Entry>,
}

impl Tables {
    pub fn get(&self, channel: ChannelId) -> Option<&Table> {
        self.by_channel.get(&channel).map(|e| &e.table)
    }

    fn entry_mut(&mut self, channel: ChannelId) -> Result<&mut Entry, GameError> {
        let e = self
            .by_channel
            .get_mut(&channel)
            .ok_or(GameError::NoGameHere)?;
        e.touched = Instant::now();
        Ok(e)
    }

    /// Open a lobby. Fails if the channel already has a table.
    pub fn open(&mut self, channel: ChannelId, lobby: Lobby) -> Result<&mut Lobby, GameError> {
        if self.by_channel.contains_key(&channel) {
            return Err(GameError::GameAlreadyHere);
        }
        self.by_channel.insert(
            channel,
            Entry {
                table: Table::Lobby(lobby),
                touched: Instant::now(),
            },
        );
        self.lobby_mut(channel)
    }

    pub fn lobby_mut(&mut self, channel: ChannelId) -> Result<&mut Lobby, GameError> {
        match &mut self.entry_mut(channel)?.table {
            Table::Lobby(l) => Ok(l),
            Table::Game(_) => Err(GameError::GameAlreadyHere),
        }
    }

    pub fn game_mut(&mut self, channel: ChannelId) -> Result<&mut Game, GameError> {
        match &mut self.entry_mut(channel)?.table {
            Table::Game(g) => Ok(g),
            Table::Lobby(_) => Err(GameError::NoGameHere),
        }
    }

    pub fn game(&self, channel: ChannelId) -> Option<&Game> {
        match self.get(channel) {
            Some(Table::Game(g)) => Some(g),
            _ => None,
        }
    }

    /// Deal and start the lobby in `channel`. Only the host may start.
    pub fn start<R: Rng + ?Sized>(
        &mut self,
        channel: ChannelId,
        user: UserId,
        library: &Library,
        rng: &mut R,
    ) -> Result<(&Game, GameEvent), GameError> {
        let lobby = self.lobby_mut(channel)?;
        lobby.ensure_can_start(user)?;
        let pool = library
            .resolve_pool(lobby.pool.as_deref())
            .ok_or(GameError::NotEnoughCharacters)?;
        let hands =
            deal(library, &pool, lobby.players.len(), rng).ok_or(GameError::NotEnoughCharacters)?;
        let mut game = Game::new(lobby.host, lobby.players.clone(), hands);
        game.spectators = lobby.spectators.iter().copied().collect();
        let opening = game.opening();
        let entry = self.entry_mut(channel)?;
        entry.table = Table::Game(game);
        match &entry.table {
            Table::Game(g) => Ok((g, opening)),
            Table::Lobby(_) => unreachable!("just replaced with a game"),
        }
    }

    /// Remove the table in `channel`.
    pub fn remove(&mut self, channel: ChannelId) -> Option<Table> {
        self.by_channel.remove(&channel).map(|e| e.table)
    }

    /// Remove tables untouched for longer than `idle`, returning them so the
    /// caller can tidy up (lock spectator threads, post a notice).
    pub fn sweep(&mut self, idle: Duration) -> Vec<(ChannelId, Table)> {
        let now = Instant::now();
        let stale: Vec<ChannelId> = self
            .by_channel
            .iter()
            .filter(|(_, e)| now.duration_since(e.touched) > idle)
            .map(|(c, _)| *c)
            .collect();
        stale
            .into_iter()
            .filter_map(|c| self.remove(c).map(|t| (c, t)))
            .collect()
    }
}
