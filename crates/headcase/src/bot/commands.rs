//! `/headcase` (players) and `/headcase-admin` (Manage Server) definitions
//! and parsing.

use serenity::all::{CommandDataOption, CommandDataOptionValue};
use std::collections::HashMap;

mod definitions;
pub use definitions::{admin_definition, play_definition};

/// Player command name.
pub const PLAY: &str = "headcase";
/// Admin command name.
pub const ADMIN: &str = "headcase-admin";

/// A parsed `/headcase` subcommand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayCommand {
    New { pool: Option<String> },
    Join,
    Leave,
    Start,
    Peek,
    Spectate,
    Ask(String),
    Guess(String),
    Pass,
    Hint,
    GiveUp,
    End,
    Solo { pool: Option<String> },
    Decks,
    Help,
}

/// A parsed `/headcase-admin` subcommand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminCommand {
    DeckSave {
        name: String,
        blurb: String,
    },
    DeckDelete {
        deck: String,
    },
    DeckShow {
        deck: String,
    },
    CharacterAdd {
        deck: String,
        name: String,
        clues: String,
        aliases: String,
    },
    CharacterRemove {
        deck: String,
        character: String,
    },
    ClueAdd {
        deck: String,
        character: String,
        clue: String,
    },
    Obscure {
        deck: String,
        character: String,
        pulled: bool,
    },
    BundleSave {
        name: String,
        decks: String,
    },
    BundleDelete {
        bundle: String,
    },
    /// The attachment is read from the interaction by the handler.
    Import,
    Export,
}

/// Scalar options of one subcommand.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Opts {
    pub strings: HashMap<String, String>,
    pub bools: HashMap<String, bool>,
}

impl Opts {
    fn s(&self, k: &str) -> String {
        self.strings.get(k).cloned().unwrap_or_default()
    }
    fn opt(&self, k: &str) -> Option<String> {
        self.strings
            .get(k)
            .cloned()
            .filter(|v| !v.trim().is_empty())
    }
    /// Read a subcommand's options from the raw interaction data.
    pub fn from_data(options: &[CommandDataOption]) -> Self {
        let mut o = Self::default();
        for opt in options {
            match &opt.value {
                CommandDataOptionValue::String(v) => {
                    o.strings.insert(opt.name.clone(), v.clone());
                }
                CommandDataOptionValue::Boolean(b) => {
                    o.bools.insert(opt.name.clone(), *b);
                }
                _ => {}
            }
        }
        o
    }
}

/// The subcommand name and its options, from a top-level command's data.
pub fn subcommand(options: &[CommandDataOption]) -> Option<(&str, Opts)> {
    let first = options.first()?;
    match &first.value {
        CommandDataOptionValue::SubCommand(inner) => {
            Some((first.name.as_str(), Opts::from_data(inner)))
        }
        _ => None,
    }
}

impl PlayCommand {
    pub fn parse(sub: &str, o: &Opts) -> Option<Self> {
        Some(match sub {
            "new" => Self::New {
                pool: o.opt("decks"),
            },
            "join" => Self::Join,
            "leave" => Self::Leave,
            "start" => Self::Start,
            "peek" => Self::Peek,
            "spectate" => Self::Spectate,
            "ask" => Self::Ask(o.s("question")),
            "guess" => Self::Guess(o.s("name")),
            "pass" => Self::Pass,
            "hint" => Self::Hint,
            "giveup" => Self::GiveUp,
            "end" => Self::End,
            "solo" => Self::Solo {
                pool: o.opt("decks"),
            },
            "decks" => Self::Decks,
            "help" => Self::Help,
            _ => return None,
        })
    }
}

impl AdminCommand {
    pub fn parse(sub: &str, o: &Opts) -> Option<Self> {
        Some(match sub {
            "deck-save" => Self::DeckSave {
                name: o.s("name"),
                blurb: o.s("blurb"),
            },
            "deck-delete" => Self::DeckDelete { deck: o.s("deck") },
            "deck-show" => Self::DeckShow { deck: o.s("deck") },
            "character-add" => Self::CharacterAdd {
                deck: o.s("deck"),
                name: o.s("name"),
                clues: o.s("clues"),
                aliases: o.s("aliases"),
            },
            "character-remove" => Self::CharacterRemove {
                deck: o.s("deck"),
                character: o.s("character"),
            },
            "clue-add" => Self::ClueAdd {
                deck: o.s("deck"),
                character: o.s("character"),
                clue: o.s("clue"),
            },
            "obscure" => Self::Obscure {
                deck: o.s("deck"),
                character: o.s("character"),
                pulled: o.bools.get("pulled").copied().unwrap_or(true),
            },
            "bundle-save" => Self::BundleSave {
                name: o.s("name"),
                decks: o.s("decks"),
            },
            "bundle-delete" => Self::BundleDelete {
                bundle: o.s("bundle"),
            },
            "import" => Self::Import,
            "export" => Self::Export,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serenity::all::Permissions;

    fn opts(pairs: &[(&str, &str)]) -> Opts {
        Opts {
            strings: pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            bools: HashMap::new(),
        }
    }

    #[test]
    fn parses_play_subcommands() {
        assert_eq!(
            PlayCommand::parse("new", &opts(&[])),
            Some(PlayCommand::New { pool: None })
        );
        assert_eq!(
            PlayCommand::parse("new", &opts(&[("decks", "Game night")])),
            Some(PlayCommand::New {
                pool: Some("Game night".into())
            })
        );
        assert_eq!(
            PlayCommand::parse("ask", &opts(&[("question", "Am I tall?")])),
            Some(PlayCommand::Ask("Am I tall?".into()))
        );
        assert_eq!(PlayCommand::parse("nope", &opts(&[])), None);
    }

    #[test]
    fn parses_admin_subcommands() {
        let o = opts(&[("deck", "marvel"), ("character", "Thor")]);
        assert_eq!(
            AdminCommand::parse("obscure", &o),
            Some(AdminCommand::Obscure {
                deck: "marvel".into(),
                character: "Thor".into(),
                pulled: true
            })
        );
    }

    #[test]
    fn definitions_fit_discords_limits_and_match_the_parsers() {
        for (def, parse) in [
            (
                play_definition(),
                Box::new(|s: &str| PlayCommand::parse(s, &Opts::default()).is_some())
                    as Box<dyn Fn(&str) -> bool>,
            ),
            (
                admin_definition(),
                Box::new(|s: &str| AdminCommand::parse(s, &Opts::default()).is_some()),
            ),
        ] {
            let json = serde_json::to_value(def).unwrap();
            let subs = json["options"].as_array().unwrap();
            assert!(subs.len() <= 25);
            for s in subs {
                let name = s["name"].as_str().unwrap();
                assert!(parse(name), "{name} isn't parsed");
                assert!(s["description"].as_str().unwrap().len() <= 100);
            }
        }
        let admin = serde_json::to_value(admin_definition()).unwrap();
        assert_eq!(
            admin["default_member_permissions"],
            Permissions::MANAGE_GUILD.bits().to_string()
        );
    }
}
