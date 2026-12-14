//! Library data types (serde shape matches the Headcase web prototype).

use serde::{Deserialize, Serialize};

/// One well-known character a player can be dealt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Character {
    #[serde(default)]
    pub id: String,
    pub name: String,
    /// Other names that count as a correct guess (real names, nicknames).
    #[serde(default)]
    pub aliases: Vec<String>,
    /// Facts any fan would agree with. One is dealt as the opening clue.
    #[serde(default)]
    pub clues: Vec<String>,
    /// Pulled by an admin as too obscure: kept in the deck but never dealt.
    #[serde(default)]
    pub obscure: bool,
}

/// A themed set of characters (e.g. "Marvel movies").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deck {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub blurb: String,
    #[serde(rename = "chars", alias = "characters", default)]
    pub characters: Vec<Character>,
}

impl Deck {
    /// Characters that can be dealt (not pulled, with a name).
    pub fn playable(&self) -> impl Iterator<Item = &Character> {
        self.characters
            .iter()
            .filter(|c| !c.obscure && !c.name.trim().is_empty())
    }

    /// Find a character by id or (normalised) name.
    pub fn find(&self, key: &str) -> Option<&Character> {
        let n = super::norm(key);
        self.characters
            .iter()
            .find(|c| c.id == key || super::norm(&c.name) == n)
    }

    /// Mutable variant of [`Deck::find`].
    pub fn find_mut(&mut self, key: &str) -> Option<&mut Character> {
        let n = super::norm(key);
        self.characters
            .iter_mut()
            .find(|c| c.id == key || super::norm(&c.name) == n)
    }
}

/// A saved mix of decks. Players are dealt from different decks in the bundle
/// when there are enough decks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bundle {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub decks: Vec<String>,
}

/// All decks and bundles.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Library {
    #[serde(default)]
    pub decks: Vec<Deck>,
    #[serde(default)]
    pub bundles: Vec<Bundle>,
}

impl Library {
    /// Find a deck by id or (normalised) name.
    pub fn deck(&self, key: &str) -> Option<&Deck> {
        let n = super::norm(key);
        self.decks
            .iter()
            .find(|d| d.id == key || super::norm(&d.name) == n)
    }

    /// Find a bundle by id or (normalised) name.
    pub fn bundle(&self, key: &str) -> Option<&Bundle> {
        let n = super::norm(key);
        self.bundles
            .iter()
            .find(|b| b.id == key || super::norm(&b.name) == n)
    }

    /// Resolve a bundle-or-deck name into deck ids. `None` = every deck.
    pub fn resolve_pool(&self, key: Option<&str>) -> Option<Vec<String>> {
        match key.map(str::trim).filter(|k| !k.is_empty()) {
            None => Some(self.decks.iter().map(|d| d.id.clone()).collect()),
            Some(k) => {
                if let Some(b) = self.bundle(k) {
                    Some(b.decks.clone())
                } else {
                    self.deck(k).map(|d| vec![d.id.clone()])
                }
            }
        }
    }
}
