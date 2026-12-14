//! Admin edits on the deck library.

use headcase::catalog::{builtin_library, CatalogError, Library};

fn tiny() -> Library {
    let mut lib = Library::default();
    lib.save_deck("Test Deck", "for tests").unwrap();
    lib.add_character(
        "test-deck",
        "Alpha",
        vec!["Is first".into()],
        vec!["A".into()],
    )
    .unwrap();
    lib
}

#[test]
fn save_deck_creates_then_updates_by_slug() {
    let mut lib = tiny();
    assert_eq!(lib.decks[0].id, "test-deck");
    lib.save_deck("test deck", "new blurb").unwrap();
    assert_eq!(lib.decks.len(), 1);
    assert_eq!(lib.decks[0].blurb, "new blurb");
    assert_eq!(lib.save_deck("  ", ""), Err(CatalogError::EmptyName));
}

#[test]
fn add_character_needs_clues_and_unique_name() {
    let mut lib = tiny();
    assert_eq!(
        lib.add_character("test-deck", "Beta", vec![], vec![]),
        Err(CatalogError::NoClues)
    );
    assert!(matches!(
        lib.add_character("Test Deck", "alpha", vec!["x".into()], vec![]),
        Err(CatalogError::DuplicateCharacter { .. })
    ));
    assert!(matches!(
        lib.add_character("nope", "Beta", vec!["x".into()], vec![]),
        Err(CatalogError::NoSuchDeck(_))
    ));
    let deck = lib
        .add_character("test-deck", "Beta", vec!["Is second".into()], vec![])
        .unwrap();
    assert_eq!(deck.characters.len(), 2);
}

#[test]
fn clue_obscure_and_remove() {
    let mut lib = tiny();
    lib.add_clue("test-deck", "Alpha", "Likes tests").unwrap();
    assert_eq!(lib.decks[0].characters[0].clues.len(), 2);
    lib.set_obscure("test-deck", "alpha", true).unwrap();
    assert_eq!(lib.decks[0].playable().count(), 0);
    lib.set_obscure("test-deck", "alpha", false).unwrap();
    assert_eq!(lib.decks[0].playable().count(), 1);
    assert!(matches!(
        lib.remove_character("test-deck", "Gamma"),
        Err(CatalogError::NoSuchCharacter { .. })
    ));
    lib.remove_character("test-deck", "Alpha").unwrap();
    assert!(lib.decks[0].characters.is_empty());
}

#[test]
fn bundles_must_name_real_decks_and_follow_deck_removal() {
    let mut lib = builtin_library();
    assert_eq!(
        lib.save_bundle("Mix", &["marvel".into(), "nope".into()]),
        Err(CatalogError::UnknownDecks(vec!["nope".into()]))
    );
    let b = lib
        .save_bundle(
            "Mix",
            &["Marvel movies".into(), "dc".into(), "marvel".into()],
        )
        .unwrap();
    assert_eq!(b.decks, ["marvel", "dc"]);
    let (_, changed) = lib.remove_deck("dc").unwrap();
    assert!(changed.iter().any(|b| b.id == "mix"));
    assert_eq!(lib.bundle("mix").unwrap().decks, ["marvel"]);
    lib.remove_bundle("Mix").unwrap();
    assert!(lib.bundle("mix").is_none());
}

#[test]
fn import_merges_by_id_and_round_trips_export() {
    let mut lib = tiny();
    let exported = serde_json::to_string(&builtin_library()).unwrap();
    assert!(
        exported.contains("\"chars\""),
        "export keeps the prototype's key"
    );
    let incoming = Library::parse_import(&exported).unwrap();
    let summary = lib.import(incoming.clone());
    assert_eq!(summary.decks_added, incoming.decks.len());
    let again = lib.import(incoming.clone());
    assert_eq!(again.decks_replaced, incoming.decks.len());
    assert_eq!(again.decks_added, 0);
}

#[test]
fn import_rejects_garbage_and_fills_missing_ids() {
    assert!(matches!(
        Library::parse_import("not json"),
        Err(CatalogError::BadJson(_))
    ));
    let lib = Library::parse_import(
        r#"{"decks":[{"name":"Cartoons","chars":[{"name":"Bugs Bunny","clues":["Is a rabbit"]},{"name":"","clues":[]}]}]}"#,
    )
    .unwrap();
    assert_eq!(lib.decks[0].id, "cartoons");
    assert_eq!(lib.decks[0].characters.len(), 1);
    assert_eq!(lib.decks[0].characters[0].id, "bugs-bunny");
}

#[test]
fn resolve_pool_takes_bundle_deck_or_everything() {
    let lib = builtin_library();
    assert_eq!(lib.resolve_pool(None).unwrap().len(), lib.decks.len());
    assert_eq!(
        lib.resolve_pool(Some("Fantasy night")).unwrap(),
        ["lotr", "warcraft"]
    );
    assert_eq!(lib.resolve_pool(Some("pokemon")).unwrap(), ["pokemon"]);
    assert!(lib.resolve_pool(Some("nope")).is_none());
}
