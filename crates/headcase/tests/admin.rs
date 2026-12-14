//! `/headcase-admin` actions against an in-memory library.

use headcase::bot::admin::{run, AdminReply};
use headcase::bot::AdminCommand;
use headcase::catalog::builtin_library;
use headcase::store::{Librarian, MemoryStore};
use std::sync::Arc;

async fn librarian() -> Librarian {
    Librarian::load(Arc::new(MemoryStore::new(builtin_library())))
        .await
        .unwrap()
}

fn text(r: AdminReply) -> String {
    match r {
        AdminReply::Text(t) => t,
        AdminReply::File { .. } => panic!("expected text"),
    }
}

#[tokio::test]
async fn builds_a_deck_and_bundle_from_commands() {
    let lib = librarian().await;
    let saved = text(
        run(
            &lib,
            AdminCommand::DeckSave {
                name: "Office".into(),
                blurb: "Sitcom".into(),
            },
            None,
        )
        .await,
    );
    assert!(saved.contains("`office`"), "{saved}");
    let added = text(
        run(
            &lib,
            AdminCommand::CharacterAdd {
                deck: "office".into(),
                name: "Michael Scott".into(),
                clues: "Regional manager; World's best boss mug".into(),
                aliases: "Michael".into(),
            },
            None,
        )
        .await,
    );
    assert!(added.contains("1 characters, 1 in play"), "{added}");
    let pulled = text(
        run(
            &lib,
            AdminCommand::Obscure {
                deck: "office".into(),
                character: "michael scott".into(),
                pulled: true,
            },
            None,
        )
        .await,
    );
    assert!(pulled.contains("0 in play"), "{pulled}");
    let bundle = text(
        run(
            &lib,
            AdminCommand::BundleSave {
                name: "TV".into(),
                decks: "office, marvel".into(),
            },
            None,
        )
        .await,
    );
    assert!(bundle.contains("office, marvel"), "{bundle}");
}

#[tokio::test]
async fn refusals_come_back_as_text() {
    let lib = librarian().await;
    let r = text(
        run(
            &lib,
            AdminCommand::DeckShow {
                deck: "nope".into(),
            },
            None,
        )
        .await,
    );
    assert!(r.contains("no deck"), "{r}");
    let r = text(run(&lib, AdminCommand::Import, None).await);
    assert!(r.contains("Attach a JSON file"), "{r}");
    let r = text(run(&lib, AdminCommand::Import, Some("not json".into())).await);
    assert!(!r.starts_with("Imported"), "{r}");
}

#[tokio::test]
async fn export_round_trips_through_import() {
    let lib = librarian().await;
    let AdminReply::File { name, body } = run(&lib, AdminCommand::Export, None).await else {
        panic!("expected a file")
    };
    assert!(name.ends_with(".json"));
    let fresh = Librarian::load(Arc::new(MemoryStore::new(Default::default())))
        .await
        .unwrap();
    let r = text(run(&fresh, AdminCommand::Import, Some(body)).await);
    assert!(r.starts_with("Imported: 8 new decks"), "{r}");
}
