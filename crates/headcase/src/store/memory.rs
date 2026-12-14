//! In-memory [`CatalogStore`] for tests and for running without Postgres.

use super::CatalogStore;
use crate::catalog::{Bundle, Deck, Library};
use std::sync::Mutex;

/// Keeps the library in process memory. Edits are lost on restart.
#[derive(Debug, Default)]
pub struct MemoryStore {
    lib: Mutex<Library>,
}

impl MemoryStore {
    pub fn new(lib: Library) -> Self {
        Self {
            lib: Mutex::new(lib),
        }
    }

    fn with<T>(&self, f: impl FnOnce(&mut Library) -> T) -> T {
        let mut guard = self.lib.lock().unwrap_or_else(|p| p.into_inner());
        f(&mut guard)
    }
}

#[async_trait::async_trait]
impl CatalogStore for MemoryStore {
    async fn load(&self) -> anyhow::Result<Library> {
        Ok(self.with(|l| l.clone()))
    }

    async fn save_deck(&self, deck: &Deck) -> anyhow::Result<()> {
        self.with(|l| match l.decks.iter_mut().find(|d| d.id == deck.id) {
            Some(d) => *d = deck.clone(),
            None => l.decks.push(deck.clone()),
        });
        Ok(())
    }

    async fn delete_deck(&self, id: &str) -> anyhow::Result<()> {
        self.with(|l| l.decks.retain(|d| d.id != id));
        Ok(())
    }

    async fn save_bundle(&self, bundle: &Bundle) -> anyhow::Result<()> {
        self.with(|l| match l.bundles.iter_mut().find(|b| b.id == bundle.id) {
            Some(b) => *b = bundle.clone(),
            None => l.bundles.push(bundle.clone()),
        });
        Ok(())
    }

    async fn delete_bundle(&self, id: &str) -> anyhow::Result<()> {
        self.with(|l| l.bundles.retain(|b| b.id != id));
        Ok(())
    }
}
