//! Buttons and the answer-in-words modal.

use super::reply::{display_name, edit, ephemeral, input_text};
use super::HeadcaseHandler;
use crate::bot::ids::{Route, WORDS_INPUT};
use crate::game::Answer;
use serenity::all::{
    ComponentInteraction, Context, CreateActionRow, CreateInputText, CreateInteractionResponse,
    CreateModal, InputTextStyle, ModalInteraction,
};

/// The modal a player answers in their own words in.
fn words_modal(channel: u64, seq: u64) -> CreateModal {
    let input = CreateInputText::new(InputTextStyle::Short, "Don't say the name.", WORDS_INPUT)
        .placeholder("e.g. Only on weekends")
        .max_length(200)
        .required(true);
    CreateModal::new(
        Route::WordsModal { channel, seq }.encode(),
        "Answer in words",
    )
    .components(vec![CreateActionRow::InputText(input)])
}

impl HeadcaseHandler {
    #[tracing::instrument(skip(self, ctx, component), fields(channel = %component.channel_id))]
    pub(super) async fn on_component(&self, ctx: &Context, component: &ComponentInteraction) {
        let Some(route) = Route::parse(&component.data.custom_id) else {
            return;
        };
        // The modal must be the first response, so open it before deferring.
        if let Route::Words { channel, seq } = route {
            let modal = CreateInteractionResponse::Modal(words_modal(channel, seq));
            if let Err(e) = component.create_response(&ctx.http, modal).await {
                tracing::error!(bot = "headcase", err = %e, "failed to open words modal");
            }
            return;
        }
        if let Err(e) = component.defer_ephemeral(&ctx.http).await {
            tracing::error!(bot = "headcase", err = %e, "failed to defer button");
            return;
        }
        let engine = self.engine(ctx);
        let user = component.user.id.get();
        let name = display_name(&component.user, component.member.as_ref());
        let text = match route {
            Route::Join(c) => engine.join(c, user, &name).await,
            Route::Leave(c) => engine.leave(c, user).await,
            Route::Start(c) => engine.start(c, user).await,
            Route::Spectate(c) => engine.spectate(c, user).await,
            Route::Peek(c) => engine.peek(c, user),
            Route::Answer {
                channel,
                seq,
                answer,
            } => engine.answer(channel, seq, user, answer).await,
            Route::Words { .. } | Route::WordsModal { .. } => return,
        };
        if let Err(e) = component.edit_response(&ctx.http, edit(text)).await {
            tracing::error!(bot = "headcase", err = %e, "failed to answer button");
        }
    }

    #[tracing::instrument(skip(self, ctx, modal), fields(channel = %modal.channel_id))]
    pub(super) async fn on_modal(&self, ctx: &Context, modal: &ModalInteraction) {
        let Some(Route::WordsModal { channel, seq }) = Route::parse(&modal.data.custom_id) else {
            return;
        };
        let words = input_text(&modal.data.components, WORDS_INPUT).unwrap_or_default();
        let text = if words.trim().is_empty() {
            "Type an answer first.".to_string()
        } else {
            self.engine(ctx)
                .answer(channel, seq, modal.user.id.get(), Answer::Words(words))
                .await
        };
        if let Err(e) = modal.create_response(&ctx.http, ephemeral(text)).await {
            tracing::error!(bot = "headcase", err = %e, "failed to answer modal");
        }
    }
}
