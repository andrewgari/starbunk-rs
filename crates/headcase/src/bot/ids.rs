//! Button and modal custom ids: `hc:<action>:<channel>[:<seq>:<code>]`.

use crate::game::Answer;

/// A parsed Headcase button or modal id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    Join(u64),
    Leave(u64),
    Start(u64),
    Spectate(u64),
    Peek(u64),
    /// A yes/no/sort of/not sure button on question `seq`.
    Answer {
        channel: u64,
        seq: u64,
        answer: Answer,
    },
    /// "Answer in words": opens the modal for question `seq`.
    Words {
        channel: u64,
        seq: u64,
    },
    /// The submitted words modal for question `seq`.
    WordsModal {
        channel: u64,
        seq: u64,
    },
}

/// The text input inside the words modal.
pub const WORDS_INPUT: &str = "hc-words";

impl Route {
    pub fn encode(&self) -> String {
        match self {
            Self::Join(c) => format!("hc:join:{c}"),
            Self::Leave(c) => format!("hc:leave:{c}"),
            Self::Start(c) => format!("hc:start:{c}"),
            Self::Spectate(c) => format!("hc:spectate:{c}"),
            Self::Peek(c) => format!("hc:peek:{c}"),
            Self::Answer {
                channel,
                seq,
                answer,
            } => format!("hc:ans:{channel}:{seq}:{}", answer.code()),
            Self::Words { channel, seq } => format!("hc:ans:{channel}:{seq}:w"),
            Self::WordsModal { channel, seq } => format!("hc:words:{channel}:{seq}"),
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        let mut parts = id.split(':');
        if parts.next()? != "hc" {
            return None;
        }
        let action = parts.next()?;
        let channel: u64 = parts.next()?.parse().ok()?;
        let route = match action {
            "join" => Self::Join(channel),
            "leave" => Self::Leave(channel),
            "start" => Self::Start(channel),
            "spectate" => Self::Spectate(channel),
            "peek" => Self::Peek(channel),
            "ans" => {
                let seq = parts.next()?.parse().ok()?;
                match parts.next()? {
                    "w" => Self::Words { channel, seq },
                    code => Self::Answer {
                        channel,
                        seq,
                        answer: Answer::from_code(code)?,
                    },
                }
            }
            "words" => Self::WordsModal {
                channel,
                seq: parts.next()?.parse().ok()?,
            },
            _ => return None,
        };
        if parts.next().is_some() {
            return None;
        }
        Some(route)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_route_round_trips_within_discords_limit() {
        let c = u64::MAX;
        for r in [
            Route::Join(c),
            Route::Leave(c),
            Route::Start(c),
            Route::Spectate(c),
            Route::Peek(c),
            Route::Answer {
                channel: c,
                seq: 9,
                answer: Answer::SortOf,
            },
            Route::Words { channel: c, seq: 9 },
            Route::WordsModal { channel: c, seq: 9 },
        ] {
            let id = r.encode();
            assert!(id.len() <= 100, "{id}");
            assert_eq!(Route::parse(&id), Some(r));
        }
    }

    #[test]
    fn rejects_foreign_and_malformed_ids() {
        assert_eq!(Route::parse("ragtime:answer:1:2"), None);
        assert_eq!(Route::parse("hc:join:x"), None);
        assert_eq!(Route::parse("hc:ans:1:2:z"), None);
        assert_eq!(Route::parse("hc:join:1:extra"), None);
    }
}
