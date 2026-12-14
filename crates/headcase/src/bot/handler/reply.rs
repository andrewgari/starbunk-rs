//! Small serenity response helpers.

use crate::bot::render::fit;
use serenity::all::{
    ActionRow, ActionRowComponent, CommandInteraction, CreateInteractionResponse,
    CreateInteractionResponseMessage, EditInteractionResponse, Member, User,
};

/// An immediate ephemeral text response.
pub(super) fn ephemeral(text: String) -> CreateInteractionResponse {
    CreateInteractionResponse::Message(
        CreateInteractionResponseMessage::new()
            .content(fit(text))
            .ephemeral(true),
    )
}

/// Content for a deferred ephemeral response.
pub(super) fn edit(text: String) -> EditInteractionResponse {
    EditInteractionResponse::new().content(fit(text))
}

/// The name shown at the table: server nickname, else display name.
pub(super) fn display_name(user: &User, member: Option<&Member>) -> String {
    member
        .and_then(|m| m.nick.clone())
        .unwrap_or_else(|| user.display_name().to_string())
}

/// Whether the invoking member has Manage Server.
pub(super) fn is_admin(command: &CommandInteraction) -> bool {
    command
        .member
        .as_ref()
        .and_then(|m| m.permissions)
        .is_some_and(|p| p.manage_guild())
}

/// The text typed into a modal input.
pub(super) fn input_text(rows: &[ActionRow], id: &str) -> Option<String> {
    rows.iter()
        .flat_map(|r| r.components.iter())
        .find_map(|c| match c {
            ActionRowComponent::InputText(input) if input.custom_id == id => input.value.clone(),
            _ => None,
        })
}
