//! Reading a player's DM in a solo game.

/// What a DM means in a solo game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SoloInput {
    Question(String),
    Guess(String),
    Skip,
    Hint,
    Assist,
    GiveUp,
    Help,
}

const GUESS_PREFIXES: &[&str] = &[
    "guess:", "guess ", "is it ", "am i ", "i'm ", "im ", "i am ",
];

/// Classify a DM. Questions are anything that isn't a command; "am I X?" with
/// a question mark is a question, without one it's a guess.
pub fn parse_input(text: &str) -> SoloInput {
    let t = text.trim();
    let lower = t.to_lowercase();
    let bare = lower.trim_end_matches(['.', '!']);
    match bare {
        "skip" | "pass" | "no guess" => return SoloInput::Skip,
        "hint" | "clue" | "another clue" => return SoloInput::Hint,
        "assist" | "stuck" | "i'm stuck" | "assist mode" => return SoloInput::Assist,
        "give up" | "giveup" | "quit" | "i give up" => return SoloInput::GiveUp,
        "help" | "rules" | "?" => return SoloInput::Help,
        _ => {}
    }
    let is_question = t.ends_with('?');
    for p in GUESS_PREFIXES {
        if lower.starts_with(p) && (p.starts_with("guess") || !is_question) {
            let name = t
                .get(p.len()..)
                .unwrap_or_default()
                .trim()
                .trim_end_matches(['?', '.', '!'])
                .trim();
            if !name.is_empty() {
                return SoloInput::Guess(name.to_string());
            }
        }
    }
    SoloInput::Question(t.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_guesses_and_questions() {
        assert_eq!(parse_input("Hint"), SoloInput::Hint);
        assert_eq!(parse_input("give up!"), SoloInput::GiveUp);
        assert_eq!(parse_input("skip"), SoloInput::Skip);
        assert_eq!(parse_input("guess Thor"), SoloInput::Guess("Thor".into()));
        assert_eq!(
            parse_input("Guess: Iron Man?"),
            SoloInput::Guess("Iron Man".into())
        );
        assert_eq!(parse_input("Is it Loki"), SoloInput::Guess("Loki".into()));
        assert_eq!(
            parse_input("I'm Batman."),
            SoloInput::Guess("Batman".into())
        );
        assert_eq!(
            parse_input("Am I a villain?"),
            SoloInput::Question("Am I a villain?".into())
        );
        assert_eq!(
            parse_input("Do I wear a cape"),
            SoloInput::Question("Do I wear a cape".into())
        );
    }
}
