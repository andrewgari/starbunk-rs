//! LLM answers about a hidden character, and guess checking.

use crate::game::{matching::is_match, Answer, Hand};
use serde::Deserialize;
use starbunk::llm::{GenerateRequest, LlmMessage, LlmService, OutputFormat, ResponseSchema};
use std::sync::Arc;

/// Answers questions about a hidden character.
#[async_trait::async_trait]
pub trait Oracle: Send + Sync {
    /// Answer `question` about `hand`'s character without naming it.
    async fn answer(&self, hand: &Hand, question: &str, assist: bool) -> anyhow::Result<Answer>;
    /// Does `guess` name the same character (nicknames, misspellings)?
    async fn same_character(&self, hand: &Hand, guess: &str) -> anyhow::Result<bool>;
}

/// Local match first, then the oracle (if any) for near misses.
pub async fn judge_guess(hand: &Hand, guess: &str, oracle: Option<&dyn Oracle>) -> bool {
    if is_match(guess, &hand.character) {
        return true;
    }
    match oracle {
        Some(o) => o.same_character(hand, guess).await.unwrap_or_else(|e| {
            tracing::warn!(bot = "headcase", err = %e, "guess check failed; treating as wrong");
            false
        }),
        None => false,
    }
}

/// Replace the character's name and aliases with "this character", so an
/// LLM slip can't give the answer away.
pub fn scrub(text: &str, hand: &Hand) -> String {
    let mut out = text.to_string();
    let c = &hand.character;
    for name in std::iter::once(&c.name).chain(c.aliases.iter()) {
        if name.chars().count() <= 2 {
            continue;
        }
        let lower = out.to_lowercase();
        let needle = name.to_lowercase();
        let mut rebuilt = String::with_capacity(out.len());
        let mut last = 0;
        for (i, _) in lower.match_indices(&needle) {
            if out.is_char_boundary(i) && out.is_char_boundary(i + needle.len()) {
                rebuilt.push_str(&out[last..i]);
                rebuilt.push_str("this character");
                last = i + needle.len();
            }
        }
        rebuilt.push_str(&out[last..]);
        out = rebuilt;
    }
    out
}

#[derive(Debug, Deserialize)]
struct RawAnswer {
    answer: String,
    #[serde(default)]
    note: String,
}

/// Turn the LLM's JSON into an [`Answer`]. In assist mode the note is kept.
pub fn parse_oracle_answer(raw: &str, hand: &Hand, assist: bool) -> anyhow::Result<Answer> {
    let json = raw
        .find('{')
        .and_then(|s| raw.rfind('}').map(|e| &raw[s..=e]))
        .ok_or_else(|| anyhow::anyhow!("no JSON in oracle reply"))?;
    let v: RawAnswer = serde_json::from_str(json)?;
    let a = scrub(v.answer.trim(), hand);
    let note = scrub(v.note.trim(), hand);
    let base = match a.to_lowercase().as_str() {
        "yes" => Answer::Yes,
        "no" => Answer::No,
        "sort of" => Answer::SortOf,
        "not sure" => Answer::NotSure,
        "not yes/no" => {
            return Ok(Answer::Words(
                "That one can't be answered yes or no. Try rephrasing it.".into(),
            ))
        }
        _ => Answer::Words(a.chars().take(60).collect()),
    };
    if assist && !note.is_empty() {
        let lead = base.to_string();
        return Ok(Answer::Words(format!(
            "{lead}. {}",
            note.chars().take(240).collect::<String>()
        )));
    }
    Ok(base)
}

/// [`Oracle`] backed by the shared LLM registry.
pub struct LlmOracle {
    llm: Arc<dyn LlmService>,
}

impl std::fmt::Debug for LlmOracle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LlmOracle").finish_non_exhaustive()
    }
}

impl LlmOracle {
    pub fn new(llm: Arc<dyn LlmService>) -> Self {
        Self { llm }
    }

    /// The prompt sent for a question (public for tests).
    pub fn question_request(hand: &Hand, question: &str, assist: bool) -> GenerateRequest {
        let c = &hand.character;
        let mode = if assist {
            "Assist mode is on: open questions are fine. Give a genuinely helpful answer."
        } else {
            "Treat it as a yes/no question. If it cannot be answered yes or no, answer \"not yes/no\"."
        };
        let system = format!(
            "You are the answerer in a party guessing game. The secret character is \"{}\" \
             (from the deck \"{}\"). Facts every fan agrees on: {}.\n\
             Answer the player's question about their own secret character truthfully, as a fan would. \
             Never say the character's name or any of their other names.\n{mode}\n\
             Reply with only JSON: {{\"answer\":\"yes\"|\"no\"|\"sort of\"|\"not sure\"|\"not yes/no\"{},\
             \"note\":\"<one short sentence, no names>\"}}",
            c.name,
            hand.deck_name,
            c.clues.join("; "),
            if assist { "|\"<a few words>\"" } else { "" },
        );
        let mut req =
            GenerateRequest::new(vec![LlmMessage::system(system), LlmMessage::user(question)]);
        req.temperature = Some(0.2);
        req.expected_output = ResponseSchema {
            format: OutputFormat::Json,
            json_schema: None,
            allowed_choices: vec![],
        };
        req
    }
}

#[async_trait::async_trait]
impl Oracle for LlmOracle {
    #[tracing::instrument(skip(self, hand, question))]
    async fn answer(&self, hand: &Hand, question: &str, assist: bool) -> anyhow::Result<Answer> {
        let resp = self
            .llm
            .generate(Self::question_request(hand, question, assist))
            .await?;
        parse_oracle_answer(&resp.text, hand, assist)
    }

    #[tracing::instrument(skip(self, hand, guess))]
    async fn same_character(&self, hand: &Hand, guess: &str) -> anyhow::Result<bool> {
        let c = &hand.character;
        let prompt =
            format!(
            "In a guessing game the secret character is \"{}\" (also known as: {}; from \"{}\"). \
             The player guessed: \"\"\"{}\"\"\". Does the guess clearly name this same character? \
             Nicknames, real names and small misspellings count. A different character, even from \
             the same franchise, does not. Reply with only JSON: {{\"match\":true|false}}",
            c.name,
            if c.aliases.is_empty() { "none".to_string() } else { c.aliases.join(", ") },
            hand.deck_name,
            guess.chars().take(100).collect::<String>(),
        );
        let mut req = GenerateRequest::new(vec![LlmMessage::user(prompt)]);
        req.temperature = Some(0.0);
        req.expected_output = ResponseSchema {
            format: OutputFormat::Json,
            json_schema: None,
            allowed_choices: vec![],
        };
        let resp = self.llm.generate(req).await?;
        Ok(resp.text.replace(' ', "").contains("\"match\":true"))
    }
}
