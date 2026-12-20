//! Why a game action was refused. `Display` is the text the player sees.

use std::fmt;

/// A refused game action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameError {
    NoGameHere,
    GameAlreadyHere,
    NotInGame,
    AlreadyJoined,
    LobbyFull,
    NotHost,
    NotEnoughPlayers,
    NotEnoughCharacters,
    NotYourTurn,
    AlreadyAsked,
    AskFirst,
    WaitForAnswer,
    NoQuestionToAnswer,
    CantAnswerOwnQuestion,
    PlayersCantSpectate,
    AssistOnly,
    NoHintsLeft,
    StaleButton,
    Finished,
}

impl fmt::Display for GameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::NoGameHere => {
                "There's no Headcase game in this channel. Start one with `/headcase new`."
            }
            Self::GameAlreadyHere => "There's already a Headcase game in this channel.",
            Self::NotInGame => "You're not playing in this game.",
            Self::AlreadyJoined => "You're already in.",
            Self::LobbyFull => "This game is full.",
            Self::NotHost => "Only the host can do that.",
            Self::NotEnoughPlayers => {
                "You need at least two players. For one player, try `/headcase solo`."
            }
            Self::NotEnoughCharacters => "Those decks don't have enough characters for everyone.",
            Self::NotYourTurn => "It's not your turn.",
            Self::AlreadyAsked => {
                "You've already asked your question this turn. Make a guess or pass."
            }
            Self::AskFirst => "Ask your question first with `/headcase ask`.",
            Self::WaitForAnswer => "Wait for someone to answer your question first.",
            Self::NoQuestionToAnswer => "There's no question waiting for an answer.",
            Self::CantAnswerOwnQuestion => "You can't answer your own question.",
            Self::PlayersCantSpectate => {
                "Players can't join the spectator thread: it shows every character. Use `/headcase peek`."
            }
            Self::AssistOnly => "Hints unlock in assist mode, once someone has guessed theirs.",
            Self::NoHintsLeft => "There are no more clues on file for your character.",
            Self::StaleButton => "That button is from an earlier question.",
            Self::Finished => "This game is over.",
        };
        f.write_str(s)
    }
}

impl std::error::Error for GameError {}
