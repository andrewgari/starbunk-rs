//! Text helpers shared by the library and guess matching.

/// Lower-case, strip accents, a leading "the ", and everything that is not
/// an ASCII letter or digit. `"The Flash"` → `"flash"`, `"Pokémon"` → `"pokemon"`.
pub fn norm(s: &str) -> String {
    let lower: String = s.to_lowercase().chars().map(fold_accent).collect();
    let trimmed = lower.trim();
    let without_the = trimmed.strip_prefix("the ").unwrap_or(trimmed);
    without_the
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// A URL-safe id: lower-case words joined by `-`, at most 40 characters.
pub fn slugify(s: &str) -> String {
    let lower: String = s.to_lowercase().chars().map(fold_accent).collect();
    let mut out = String::new();
    for c in lower.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-');
    out.chars()
        .take(40)
        .collect::<String>()
        .trim_end_matches('-')
        .to_string()
}

/// Split a `;`- or `,`-separated admin input into trimmed, non-empty items.
/// Semicolons win when present, so clues may contain commas.
pub fn split_list(s: &str) -> Vec<String> {
    let sep = if s.contains(';') { ';' } else { ',' };
    s.split(sep)
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(String::from)
        .collect()
}

fn fold_accent(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        'ý' | 'ÿ' => 'y',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn norm_strips_case_accents_and_leading_the() {
        assert_eq!(norm("The Flash"), "flash");
        assert_eq!(norm("Pokémon"), "pokemon");
        assert_eq!(norm("  Star-Lord "), "starlord");
        assert_eq!(norm("T'Challa"), "tchalla");
    }

    #[test]
    fn slugify_makes_dashed_ids() {
        assert_eq!(slugify("Iron Man"), "iron-man");
        assert_eq!(slugify("  Kel'Thuzad!! "), "kel-thuzad");
        assert_eq!(
            slugify("Pokémon, first generation"),
            "pokemon-first-generation"
        );
        assert!(slugify(&"x".repeat(80)).len() <= 40);
    }

    #[test]
    fn split_list_prefers_semicolons() {
        assert_eq!(split_list("a; b ;; c"), ["a", "b", "c"]);
        assert_eq!(split_list("Is tall, wears red"), ["Is tall", "wears red"]);
        assert_eq!(
            split_list("Has a hat, a cane; Is old"),
            ["Has a hat, a cane", "Is old"]
        );
    }
}
