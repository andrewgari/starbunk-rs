//! Admin edits go through the librarian and land in the store.

use headcase::catalog::builtin_library;
use headcase::store::{CatalogStore, EditError, Librarian, MemoryStore};
use std::sync::Arc;

async fn setup() -> (Arc<MemoryStore>, Librarian) {
    let store = Arc::new(MemoryStore::new(builtin_library()));
    let lib = Librarian::load(store.clone()).await.unwrap();
    (store, lib)
}

#[tokio::test]
async fn edits_are_saved_to_the_store() {
    let (store, lib) = setup().await;
    lib.save_deck("Cartoons", "Saturday mornings")
        .await
        .unwrap();
    lib.add_character(
        "cartoons",
        "Bugs Bunny",
        vec!["Is a rabbit".into()],
        vec!["Bugs".into()],
    )
    .await
    .unwrap();
    lib.set_obscure("marvel", "Nick Fury", true).await.unwrap();
    lib.save_bundle("Toons", &["cartoons".into(), "nintendo".into()])
        .await
        .unwrap();
    let saved = store.load().await.unwrap();
    assert_eq!(saved.deck("cartoons").unwrap().characters.len(), 1);
    assert!(
        saved
            .deck("marvel")
            .unwrap()
            .find("Nick Fury")
            .unwrap()
            .obscure
    );
    assert_eq!(
        saved.bundle("toons").unwrap().decks,
        ["cartoons", "nintendo"]
    );
    assert_eq!(lib.snapshot().await, saved);
}

#[tokio::test]
async fn refused_edits_change_nothing() {
    let (store, lib) = setup().await;
    let before = lib.snapshot().await;
    let err = lib.add_clue("marvel", "Nobody", "x").await.unwrap_err();
    assert!(matches!(err, EditError::Refused(_)));
    assert!(err.to_string().contains("no character called"));
    assert_eq!(lib.snapshot().await, before);
    assert_eq!(store.load().await.unwrap(), before);
}

#[tokio::test]
async fn removing_a_deck_updates_bundles_in_the_store() {
    let (store, lib) = setup().await;
    lib.remove_deck("lotr").await.unwrap();
    let saved = store.load().await.unwrap();
    assert!(saved.deck("lotr").is_none());
    assert_eq!(saved.bundle("fantasy").unwrap().decks, ["warcraft"]);
}

#[tokio::test]
async fn import_and_export_round_trip() {
    let store = Arc::new(MemoryStore::default());
    let lib = Librarian::load(store.clone()).await.unwrap();
    let json = serde_json::to_string(&builtin_library()).unwrap();
    let summary = lib.import_json(&json).await.unwrap();
    assert_eq!(summary.decks_added, builtin_library().decks.len());
    let exported = lib.export_json().await;
    let back: headcase::catalog::Library = serde_json::from_str(&exported).unwrap();
    assert_eq!(back, builtin_library());
    assert_eq!(store.load().await.unwrap(), back);
}
