//! Does a typed guess name the hidden character?
//!
//! Ported from the Headcase prototype: a guess matches when it equals the
//! name or an alias after normalising, or when it equals one distinctive word
//! (4+ letters, not a title like "captain") of the name or an alias. So
//! "Stark" matches Tony Stark, but "Captain" doesn't match Captain America.

use crate::catalog::{norm, Character};

const STOP: &[&str] = &[
    "the", "of", "king", "queen", "princess", "prince", "captain", "doctor", "man", "lord",
    "emperor", "black", "green", "super",
];

/// Local, deterministic match check.
pub fn is_match(guess: &str, character: &Character) -> bool {
    let g = norm(guess);
    if g.is_empty() {
        return false;
    }
    std::iter::once(&character.name)
        .chain(character.aliases.iter())
        .any(|name| {
            norm(name) == g
                || name
                    .to_lowercase()
                    .split(|c: char| c.is_whitespace() || c == '-')
                    .any(|w| w.chars().count() >= 4 && !STOP.contains(&w) && norm(w) == g)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(name: &str, aliases: &[&str]) -> Character {
        Character {
            id: String::new(),
            name: name.into(),
            aliases: aliases.iter().map(|s| s.to_string()).collect(),
            clues: vec![],
            obscure: false,
        }
    }

    #[test]
    fn matches_name_alias_and_distinctive_word() {
        let iron = ch("Iron Man", &["Tony Stark", "Tony"]);
        assert!(is_match("iron man", &iron));
        assert!(is_match("Ironman", &iron));
        assert!(is_match("tony", &iron));
        assert!(is_match("Stark", &iron));
        assert!(!is_match("man", &iron));
        assert!(!is_match("", &iron));
        assert!(!is_match("Thor", &iron));
    }

    #[test]
    fn titles_alone_never_match() {
        let cap = ch("Captain America", &["Steve Rogers"]);
        assert!(!is_match("captain", &cap));
        assert!(is_match("America", &cap));
        assert!(is_match("the captain america", &cap));
    }

    #[test]
    fn accents_and_hyphens() {
        let p = ch("Star-Lord", &["Peter Quill"]);
        assert!(is_match("starlord", &p));
        assert!(is_match("Quill", &p));
        let poke = ch("Pokémon Trainer", &[]);
        assert!(is_match("pokemon trainer", &poke));
    }
}
