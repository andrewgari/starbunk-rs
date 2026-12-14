//! The command definitions registered with Discord.

use super::{ADMIN, PLAY};
use serenity::all::{
    CommandOptionType, CreateCommand, CreateCommandOption, InteractionContext, Permissions,
};

fn sub(name: &str, desc: &str) -> CreateCommandOption {
    CreateCommandOption::new(CommandOptionType::SubCommand, name, desc)
}

fn text(name: &str, desc: &str, required: bool) -> CreateCommandOption {
    CreateCommandOption::new(CommandOptionType::String, name, desc)
        .required(required)
        .max_length(300)
}

/// `/headcase` as registered with Discord.
pub fn play_definition() -> CreateCommand {
    let decks = || text("decks", "Bundle or deck name (default: every deck)", false);
    CreateCommand::new(PLAY)
        .description("Headcase: everyone can see who you are, except you")
        .contexts(vec![InteractionContext::Guild])
        .add_option(sub("new", "Open a Headcase table in this channel").add_sub_option(decks()))
        .add_option(sub("join", "Join the table in this channel"))
        .add_option(sub("leave", "Leave the table before it starts"))
        .add_option(sub("start", "Deal the characters (host only)"))
        .add_option(sub(
            "peek",
            "Privately see the characters you're allowed to see",
        ))
        .add_option(sub("spectate", "Watch: join the private spectator thread"))
        .add_option(
            sub("ask", "Ask one yes/no question about your character").add_sub_option(text(
                "question",
                "Your question",
                true,
            )),
        )
        .add_option(
            sub("guess", "Guess who you are (ends your turn)").add_sub_option(text(
                "name",
                "Who you think you are",
                true,
            )),
        )
        .add_option(sub("pass", "Skip your guess (ends your turn)"))
        .add_option(sub("hint", "Get another clue (assist mode)"))
        .add_option(sub("giveup", "Stop guessing"))
        .add_option(sub("end", "End the game (host or admin)"))
        .add_option(sub("solo", "Play alone in your DMs").add_sub_option(decks()))
        .add_option(sub("decks", "List the decks and bundles"))
        .add_option(sub("help", "How to play"))
}

/// `/headcase-admin`, visible to Manage Server by default.
pub fn admin_definition() -> CreateCommand {
    let deck = || text("deck", "Deck name or id", true);
    let character = || text("character", "Character name", true);
    CreateCommand::new(ADMIN)
        .description("Manage Headcase decks and bundles")
        .default_member_permissions(Permissions::MANAGE_GUILD)
        .contexts(vec![InteractionContext::Guild])
        .add_option(
            sub("deck-save", "Create a deck, or update its description")
                .add_sub_option(text("name", "Deck name", true))
                .add_sub_option(text("blurb", "Short description", false)),
        )
        .add_option(sub("deck-delete", "Delete a deck").add_sub_option(deck()))
        .add_option(
            sub("deck-show", "List a deck's characters and clues (spoilers)")
                .add_sub_option(deck()),
        )
        .add_option(
            sub("character-add", "Add a character")
                .add_sub_option(deck())
                .add_sub_option(text("name", "Character name", true))
                .add_sub_option(text("clues", "Obvious facts, separated by ;", true))
                .add_sub_option(text(
                    "aliases",
                    "Other names that count, separated by ;",
                    false,
                )),
        )
        .add_option(
            sub("character-remove", "Remove a character")
                .add_sub_option(deck())
                .add_sub_option(character()),
        )
        .add_option(
            sub("clue-add", "Add a clue to a character")
                .add_sub_option(deck())
                .add_sub_option(character())
                .add_sub_option(text("clue", "An obvious fact any fan agrees with", true)),
        )
        .add_option(
            sub(
                "obscure",
                "Pull a too-obscure character from deals (or put it back)",
            )
            .add_sub_option(deck())
            .add_sub_option(character())
            .add_sub_option(CreateCommandOption::new(
                CommandOptionType::Boolean,
                "pulled",
                "true to pull (default), false to restore",
            )),
        )
        .add_option(
            sub("bundle-save", "Create or replace a bundle of decks")
                .add_sub_option(text("name", "Bundle name", true))
                .add_sub_option(text(
                    "decks",
                    "Deck names or ids, separated by , or ;",
                    true,
                )),
        )
        .add_option(sub("bundle-delete", "Delete a bundle").add_sub_option(text(
            "bundle",
            "Bundle name or id",
            true,
        )))
        .add_option(
            sub("import", "Import decks and bundles from a JSON file").add_sub_option(
                CreateCommandOption::new(CommandOptionType::Attachment, "file", "Library JSON")
                    .required(true),
            ),
        )
        .add_option(sub("export", "Download the whole library as JSON"))
}
