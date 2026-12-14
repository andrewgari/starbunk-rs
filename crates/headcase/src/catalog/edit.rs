//! Admin edits on a [`Library`]. Each returns the changed deck or bundle so the
//! caller can persist just that row.

use super::{norm, slugify, Bundle, CatalogError, Character, Deck, Library};

/// What a JSON import changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportSummary {
    pub decks_added: usize,
    pub decks_replaced: usize,
    pub bundles_added: usize,
    pub bundles_replaced: usize,
}

impl Library {
    fn deck_mut(&mut self, key: &str) -> Result<&mut Deck, CatalogError> {
        let n = norm(key);
        self.decks
            .iter_mut()
            .find(|d| d.id == key || norm(&d.name) == n)
            .ok_or_else(|| CatalogError::NoSuchDeck(key.to_string()))
    }

    /// Create a deck, or rename / re-describe an existing one with the same id.
    pub fn save_deck(&mut self, name: &str, blurb: &str) -> Result<Deck, CatalogError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CatalogError::EmptyName);
        }
        let id = slugify(name);
        if let Ok(deck) = self.deck_mut(&id) {
            deck.name = name.to_string();
            deck.blurb = blurb.trim().to_string();
            return Ok(deck.clone());
        }
        let deck = Deck {
            id,
            name: name.to_string(),
            blurb: blurb.trim().to_string(),
            characters: Vec::new(),
        };
        self.decks.push(deck.clone());
        Ok(deck)
    }

    /// Delete a deck and drop it from every bundle. Returns the removed deck
    /// and the bundles that changed.
    pub fn remove_deck(&mut self, key: &str) -> Result<(Deck, Vec<Bundle>), CatalogError> {
        let id = self.deck_mut(key)?.id.clone();
        let pos = self
            .decks
            .iter()
            .position(|d| d.id == id)
            .ok_or_else(|| CatalogError::NoSuchDeck(key.to_string()))?;
        let deck = self.decks.remove(pos);
        let mut changed = Vec::new();
        for b in &mut self.bundles {
            if b.decks.contains(&id) {
                b.decks.retain(|d| d != &id);
                changed.push(b.clone());
            }
        }
        Ok((deck, changed))
    }

    /// Add a character with its clues and aliases.
    pub fn add_character(
        &mut self,
        deck: &str,
        name: &str,
        clues: Vec<String>,
        aliases: Vec<String>,
    ) -> Result<Deck, CatalogError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CatalogError::EmptyName);
        }
        if clues.is_empty() {
            return Err(CatalogError::NoClues);
        }
        let d = self.deck_mut(deck)?;
        if d.find(name).is_some() {
            return Err(CatalogError::DuplicateCharacter {
                deck: d.name.clone(),
                character: name.to_string(),
            });
        }
        let mut id = slugify(name);
        while d.characters.iter().any(|c| c.id == id) {
            id.push('x');
        }
        d.characters.push(Character {
            id,
            name: name.to_string(),
            aliases,
            clues,
            obscure: false,
        });
        Ok(d.clone())
    }

    fn character_mut(&mut self, deck: &str, who: &str) -> Result<&mut Character, CatalogError> {
        let d = self.deck_mut(deck)?;
        let deck_name = d.name.clone();
        d.find_mut(who).ok_or(CatalogError::NoSuchCharacter {
            deck: deck_name,
            character: who.to_string(),
        })
    }

    /// Remove a character from a deck.
    pub fn remove_character(&mut self, deck: &str, who: &str) -> Result<Deck, CatalogError> {
        let id = self.character_mut(deck, who)?.id.clone();
        let d = self.deck_mut(deck)?;
        d.characters.retain(|c| c.id != id);
        Ok(d.clone())
    }

    /// Add one clue to a character.
    pub fn add_clue(&mut self, deck: &str, who: &str, clue: &str) -> Result<Deck, CatalogError> {
        let clue = clue.trim();
        if clue.is_empty() {
            return Err(CatalogError::NoClues);
        }
        self.character_mut(deck, who)?.clues.push(clue.to_string());
        Ok(self.deck_mut(deck)?.clone())
    }

    /// Pull a character from future deals (or put it back).
    pub fn set_obscure(
        &mut self,
        deck: &str,
        who: &str,
        pulled: bool,
    ) -> Result<Deck, CatalogError> {
        self.character_mut(deck, who)?.obscure = pulled;
        Ok(self.deck_mut(deck)?.clone())
    }

    /// Create or replace a bundle. Every deck must exist.
    pub fn save_bundle(&mut self, name: &str, decks: &[String]) -> Result<Bundle, CatalogError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CatalogError::EmptyName);
        }
        let mut ids = Vec::new();
        let mut missing = Vec::new();
        for key in decks {
            match self.deck(key) {
                Some(d) if !ids.contains(&d.id) => ids.push(d.id.clone()),
                Some(_) => {}
                None => missing.push(key.clone()),
            }
        }
        if !missing.is_empty() {
            return Err(CatalogError::UnknownDecks(missing));
        }
        let bundle = Bundle {
            id: slugify(name),
            name: name.to_string(),
            decks: ids,
        };
        match self.bundles.iter_mut().find(|b| b.id == bundle.id) {
            Some(existing) => *existing = bundle.clone(),
            None => self.bundles.push(bundle.clone()),
        }
        Ok(bundle)
    }

    /// Delete a bundle.
    pub fn remove_bundle(&mut self, key: &str) -> Result<Bundle, CatalogError> {
        let id = self
            .bundle(key)
            .map(|b| b.id.clone())
            .ok_or_else(|| CatalogError::NoSuchBundle(key.to_string()))?;
        let pos = self
            .bundles
            .iter()
            .position(|b| b.id == id)
            .ok_or_else(|| CatalogError::NoSuchBundle(key.to_string()))?;
        Ok(self.bundles.remove(pos))
    }

    /// Merge an exported library: decks and bundles with a matching id are
    /// replaced, new ones are added, nothing is deleted.
    pub fn import(&mut self, incoming: Library) -> ImportSummary {
        let mut s = ImportSummary::default();
        for deck in incoming.decks {
            match self.decks.iter_mut().find(|d| d.id == deck.id) {
                Some(existing) => {
                    *existing = deck;
                    s.decks_replaced += 1;
                }
                None => {
                    self.decks.push(deck);
                    s.decks_added += 1;
                }
            }
        }
        for bundle in incoming.bundles {
            match self.bundles.iter_mut().find(|b| b.id == bundle.id) {
                Some(existing) => {
                    *existing = bundle;
                    s.bundles_replaced += 1;
                }
                None => {
                    self.bundles.push(bundle);
                    s.bundles_added += 1;
                }
            }
        }
        s
    }

    /// Parse and sanity-check library JSON from an admin upload.
    pub fn parse_import(json: &str) -> Result<Library, CatalogError> {
        let mut lib: Library =
            serde_json::from_str(json).map_err(|e| CatalogError::BadJson(e.to_string()))?;
        for deck in &mut lib.decks {
            if deck.id.trim().is_empty() {
                deck.id = slugify(&deck.name);
            }
            if deck.id.is_empty() {
                return Err(CatalogError::EmptyName);
            }
            for c in &mut deck.characters {
                if c.id.trim().is_empty() {
                    c.id = slugify(&c.name);
                }
            }
            deck.characters.retain(|c| !c.name.trim().is_empty());
        }
        for b in &mut lib.bundles {
            if b.id.trim().is_empty() {
                b.id = slugify(&b.name);
            }
        }
        Ok(lib)
    }
}
