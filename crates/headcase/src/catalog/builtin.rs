//! The built-in sample library (the same decks as the Headcase web prototype).

use super::Library;

const DEFAULT_JSON: &str = include_str!("../../decks/default.json");

/// The bundled sample decks and bundles, used to seed an empty store.
pub fn builtin_library() -> Library {
    serde_json::from_str(DEFAULT_JSON).expect("decks/default.json is valid library JSON")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_library_parses_and_is_consistent() {
        let lib = builtin_library();
        assert!(lib.decks.len() >= 8);
        for deck in &lib.decks {
            assert!(deck.playable().count() >= 10, "{} is too small", deck.id);
            for c in &deck.characters {
                assert!(!c.clues.is_empty(), "{} has no clues", c.name);
            }
        }
        for bundle in &lib.bundles {
            for id in &bundle.decks {
                assert!(
                    lib.deck(id).is_some(),
                    "bundle {} names missing deck {id}",
                    bundle.id
                );
            }
        }
    }
}
