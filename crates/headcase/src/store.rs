//! Persistence for the deck library.
//!
//! [`CatalogStore`] saves one deck or bundle at a time. [`Librarian`] keeps
//! the whole library in memory for dealing and applies admin edits, saving
//! only the rows each edit changed.

mod librarian;
mod memory;
mod postgres;

pub use librarian::{EditError, Librarian};
pub use memory::MemoryStore;
pub use postgres::PgCatalogStore;

use crate::catalog::{Bundle, Deck, Library};

/// Row-level storage for decks and bundles.
#[async_trait::async_trait]
pub trait CatalogStore: Send + Sync {
    /// Everything stored.
    async fn load(&self) -> anyhow::Result<Library>;
    async fn save_deck(&self, deck: &Deck) -> anyhow::Result<()>;
    async fn delete_deck(&self, id: &str) -> anyhow::Result<()>;
    async fn save_bundle(&self, bundle: &Bundle) -> anyhow::Result<()>;
    async fn delete_bundle(&self, id: &str) -> anyhow::Result<()>;
}
