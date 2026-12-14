//! The live library plus its store.

use super::CatalogStore;
use crate::catalog::{Bundle, CatalogError, Deck, ImportSummary, Library};
use std::sync::Arc;
use tokio::sync::RwLock;

/// Admin edit outcome: a refusal the admin should see, or a storage failure.
#[derive(Debug)]
pub enum EditError {
    Refused(CatalogError),
    Storage(anyhow::Error),
}

impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(e) => write!(f, "{e}"),
            Self::Storage(_) => write!(f, "The change couldn't be saved. Check the bot's logs."),
        }
    }
}

/// Owns the in-memory library and keeps the store in step with it.
pub struct Librarian {
    lib: RwLock<Library>,
    store: Arc<dyn CatalogStore>,
}

impl std::fmt::Debug for Librarian {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Librarian").finish_non_exhaustive()
    }
}

enum Changed {
    Deck(Deck),
    DeckGone(String, Vec<Bundle>),
    Bundle(Bundle),
    BundleGone(String),
    Many(Library),
}

impl Librarian {
    /// Load everything from `store`.
    pub async fn load(store: Arc<dyn CatalogStore>) -> anyhow::Result<Self> {
        let lib = store.load().await?;
        Ok(Self {
            lib: RwLock::new(lib),
            store,
        })
    }

    /// A snapshot of the library (cheap enough: a few hundred characters).
    pub async fn snapshot(&self) -> Library {
        self.lib.read().await.clone()
    }

    /// Apply `edit` in memory, then persist what it changed. The write lock
    /// is held across the store call so concurrent edits stay ordered.
    async fn apply(
        &self,
        edit: impl FnOnce(&mut Library) -> Result<Changed, CatalogError>,
    ) -> Result<(), EditError> {
        let mut lib = self.lib.write().await;
        let mut draft = lib.clone();
        let changed = edit(&mut draft).map_err(EditError::Refused)?;
        let s = &self.store;
        let saved = match &changed {
            Changed::Deck(d) => s.save_deck(d).await,
            Changed::DeckGone(id, bundles) => {
                async {
                    s.delete_deck(id).await?;
                    for b in bundles {
                        s.save_bundle(b).await?;
                    }
                    Ok(())
                }
                .await
            }
            Changed::Bundle(b) => s.save_bundle(b).await,
            Changed::BundleGone(id) => s.delete_bundle(id).await,
            Changed::Many(incoming) => {
                async {
                    for d in &incoming.decks {
                        s.save_deck(d).await?;
                    }
                    for b in &incoming.bundles {
                        s.save_bundle(b).await?;
                    }
                    Ok(())
                }
                .await
            }
        };
        if let Err(e) = saved {
            tracing::error!(bot = "headcase", err = %e, "library save failed");
            return Err(EditError::Storage(e));
        }
        *lib = draft;
        Ok(())
    }

    pub async fn save_deck(&self, name: &str, blurb: &str) -> Result<Deck, EditError> {
        let mut out = None;
        self.apply(|l| {
            let d = l.save_deck(name, blurb)?;
            out = Some(d.clone());
            Ok(Changed::Deck(d))
        })
        .await?;
        Ok(out.expect("set on success"))
    }

    pub async fn remove_deck(&self, deck: &str) -> Result<Deck, EditError> {
        let mut out = None;
        self.apply(|l| {
            let (d, bundles) = l.remove_deck(deck)?;
            let id = d.id.clone();
            out = Some(d);
            Ok(Changed::DeckGone(id, bundles))
        })
        .await?;
        Ok(out.expect("set on success"))
    }

    pub async fn add_character(
        &self,
        deck: &str,
        name: &str,
        clues: Vec<String>,
        aliases: Vec<String>,
    ) -> Result<Deck, EditError> {
        self.deck_edit(|l| l.add_character(deck, name, clues, aliases))
            .await
    }

    pub async fn remove_character(&self, deck: &str, who: &str) -> Result<Deck, EditError> {
        self.deck_edit(|l| l.remove_character(deck, who)).await
    }

    pub async fn add_clue(&self, deck: &str, who: &str, clue: &str) -> Result<Deck, EditError> {
        self.deck_edit(|l| l.add_clue(deck, who, clue)).await
    }

    pub async fn set_obscure(
        &self,
        deck: &str,
        who: &str,
        pulled: bool,
    ) -> Result<Deck, EditError> {
        self.deck_edit(|l| l.set_obscure(deck, who, pulled)).await
    }

    async fn deck_edit(
        &self,
        f: impl FnOnce(&mut Library) -> Result<Deck, CatalogError>,
    ) -> Result<Deck, EditError> {
        let mut out = None;
        self.apply(|l| {
            let d = f(l)?;
            out = Some(d.clone());
            Ok(Changed::Deck(d))
        })
        .await?;
        Ok(out.expect("set on success"))
    }

    pub async fn save_bundle(&self, name: &str, decks: &[String]) -> Result<Bundle, EditError> {
        let mut out = None;
        self.apply(|l| {
            let b = l.save_bundle(name, decks)?;
            out = Some(b.clone());
            Ok(Changed::Bundle(b))
        })
        .await?;
        Ok(out.expect("set on success"))
    }

    pub async fn remove_bundle(&self, bundle: &str) -> Result<Bundle, EditError> {
        let mut out = None;
        self.apply(|l| {
            let b = l.remove_bundle(bundle)?;
            out = Some(b.clone());
            Ok(Changed::BundleGone(b.id))
        })
        .await?;
        Ok(out.expect("set on success"))
    }

    /// Merge uploaded library JSON.
    pub async fn import_json(&self, json: &str) -> Result<ImportSummary, EditError> {
        let incoming = Library::parse_import(json).map_err(EditError::Refused)?;
        let mut out = None;
        self.apply(|l| {
            out = Some(l.import(incoming.clone()));
            Ok(Changed::Many(incoming))
        })
        .await?;
        Ok(out.expect("set on success"))
    }

    /// The whole library as pretty JSON (for `/headcase-admin export`).
    pub async fn export_json(&self) -> String {
        serde_json::to_string_pretty(&*self.lib.read().await).unwrap_or_else(|_| "{}".into())
    }
}
