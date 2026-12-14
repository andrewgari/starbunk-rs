//! One-player games in DMs.
//!
//! The player asks about their hidden character in plain messages and an LLM
//! (the workspace's shared [`starbunk::llm`] registry) answers as the other
//! player would. Without an LLM configured, solo play runs on hints: each
//! turn reveals one more true clue, then you guess.

mod input;
mod oracle;
mod session;

pub use input::{parse_input, SoloInput};
pub use oracle::{judge_guess, parse_oracle_answer, scrub, LlmOracle, Oracle};
pub use session::{SoloError, SoloGame};
