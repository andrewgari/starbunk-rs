//! Errors from library edits, worded for the admin who made the edit.

use std::fmt;

/// Why a library edit was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogError {
    NoSuchDeck(String),
    NoSuchCharacter {
        deck: String,
        character: String,
    },
    NoSuchBundle(String),
    DuplicateCharacter {
        deck: String,
        character: String,
    },
    EmptyName,
    NoClues,
    /// A bundle named decks that don't exist.
    UnknownDecks(Vec<String>),
    BadJson(String),
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSuchDeck(d) => write!(f, "There's no deck called \"{d}\"."),
            Self::NoSuchCharacter { deck, character } => {
                write!(
                    f,
                    "The {deck} deck has no character called \"{character}\"."
                )
            }
            Self::NoSuchBundle(b) => write!(f, "There's no bundle called \"{b}\"."),
            Self::DuplicateCharacter { deck, character } => {
                write!(f, "The {deck} deck already has {character}.")
            }
            Self::EmptyName => write!(f, "The name can't be empty."),
            Self::NoClues => write!(f, "Add at least one clue."),
            Self::UnknownDecks(ds) => write!(f, "These decks don't exist: {}.", ds.join(", ")),
            Self::BadJson(e) => write!(f, "That file isn't valid library JSON: {e}"),
        }
    }
}

impl std::error::Error for CatalogError {}
