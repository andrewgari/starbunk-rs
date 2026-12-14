//! Answers to a player's question.

use std::fmt;

/// How someone answered a question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    SortOf,
    NotSure,
    /// A worded answer (assist mode, or solo answers from the LLM).
    Words(String),
}

impl Answer {
    /// Short code used in button custom ids.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Yes => "y",
            Self::No => "n",
            Self::SortOf => "s",
            Self::NotSure => "u",
            Self::Words(_) => "w",
        }
    }

    /// Parse a button code (`w` needs the modal text, so it isn't parsed here).
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "y" => Some(Self::Yes),
            "n" => Some(Self::No),
            "s" => Some(Self::SortOf),
            "u" => Some(Self::NotSure),
            _ => None,
        }
    }
}

impl fmt::Display for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Yes => write!(f, "Yes"),
            Self::No => write!(f, "No"),
            Self::SortOf => write!(f, "Sort of"),
            Self::NotSure => write!(f, "Not sure"),
            Self::Words(w) => write!(f, "{w}"),
        }
    }
}
