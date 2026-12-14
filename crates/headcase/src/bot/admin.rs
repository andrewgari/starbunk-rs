//! `/headcase-admin` actions, Discord-free so they're testable.

use super::commands::AdminCommand;
use super::render;
use crate::catalog::{split_list, Deck};
use crate::store::{EditError, Librarian};

/// Largest import file accepted, in bytes.
pub const MAX_IMPORT_BYTES: u32 = 1024 * 1024;

/// What the admin sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminReply {
    Text(String),
    /// A JSON file to attach (export).
    File {
        name: String,
        body: String,
    },
}

fn deck_line(verb: &str, d: &Deck) -> AdminReply {
    let playable = d.playable().count();
    AdminReply::Text(format!(
        "{verb} **{}** (`{}`): {} characters, {playable} in play.",
        render::esc(&d.name),
        d.id,
        d.characters.len()
    ))
}

fn done(res: Result<Deck, EditError>, verb: &str) -> AdminReply {
    match res {
        Ok(d) => deck_line(verb, &d),
        Err(e) => AdminReply::Text(e.to_string()),
    }
}

/// Run one admin command. `import` text (already downloaded) is passed in.
pub async fn run(lib: &Librarian, cmd: AdminCommand, import: Option<String>) -> AdminReply {
    use AdminCommand as A;
    match cmd {
        A::DeckSave { name, blurb } => done(lib.save_deck(&name, &blurb).await, "Saved deck"),
        A::DeckDelete { deck } => match lib.remove_deck(&deck).await {
            Ok(d) => AdminReply::Text(format!(
                "Deleted deck **{}**. Bundles no longer list it.",
                render::esc(&d.name)
            )),
            Err(e) => AdminReply::Text(e.to_string()),
        },
        A::DeckShow { deck } => {
            let snap = lib.snapshot().await;
            AdminReply::Text(match snap.deck(&deck) {
                Some(d) => render::deck_detail(d),
                None => crate::catalog::CatalogError::NoSuchDeck(deck).to_string(),
            })
        }
        A::CharacterAdd {
            deck,
            name,
            clues,
            aliases,
        } => done(
            lib.add_character(&deck, &name, split_list(&clues), split_list(&aliases))
                .await,
            "Updated deck",
        ),
        A::CharacterRemove { deck, character } => done(
            lib.remove_character(&deck, &character).await,
            "Updated deck",
        ),
        A::ClueAdd {
            deck,
            character,
            clue,
        } => done(lib.add_clue(&deck, &character, &clue).await, "Updated deck"),
        A::Obscure {
            deck,
            character,
            pulled,
        } => done(
            lib.set_obscure(&deck, &character, pulled).await,
            if pulled {
                "Pulled from deals. Deck"
            } else {
                "Back in play. Deck"
            },
        ),
        A::BundleSave { name, decks } => match lib.save_bundle(&name, &split_list(&decks)).await {
            Ok(b) => AdminReply::Text(format!(
                "Saved bundle **{}** (`{}`): {}.",
                render::esc(&b.name),
                b.id,
                b.decks.join(", ")
            )),
            Err(e) => AdminReply::Text(e.to_string()),
        },
        A::BundleDelete { bundle } => match lib.remove_bundle(&bundle).await {
            Ok(b) => AdminReply::Text(format!("Deleted bundle **{}**.", render::esc(&b.name))),
            Err(e) => AdminReply::Text(e.to_string()),
        },
        A::Import => match import {
            None => AdminReply::Text(format!(
                "Attach a JSON file under {} KB.",
                MAX_IMPORT_BYTES / 1024
            )),
            Some(json) => match lib.import_json(&json).await {
                Ok(s) => AdminReply::Text(format!(
                    "Imported: {} new decks, {} replaced; {} new bundles, {} replaced.",
                    s.decks_added, s.decks_replaced, s.bundles_added, s.bundles_replaced
                )),
                Err(e) => AdminReply::Text(e.to_string()),
            },
        },
        A::Export => AdminReply::File {
            name: "headcase-library.json".into(),
            body: lib.export_json().await,
        },
    }
}
