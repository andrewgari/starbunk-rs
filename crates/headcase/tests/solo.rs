//! Solo play: turn rules, LLM answers and guess judging with a fake LLM.

use headcase::catalog::Character;
use headcase::game::{Answer, Hand};
use headcase::solo::{
    judge_guess, parse_oracle_answer, scrub, LlmOracle, Oracle, SoloError, SoloGame,
};
use starbunk::llm::{EmbedRequest, EmbedResponse, GenerateRequest, GenerateResponse, LlmService};
use std::sync::{Arc, Mutex};

fn hand() -> Hand {
    Hand {
        deck_id: "marvel".into(),
        deck_name: "Marvel movies".into(),
        character: Character {
            id: "thor".into(),
            name: "Thor".into(),
            aliases: vec!["Thor Odinson".into()],
            clues: vec![
                "Is a god".into(),
                "Wields a hammer".into(),
                "Has a brother".into(),
            ],
            obscure: false,
        },
        opening_clue: "Is a god".into(),
    }
}

struct FakeLlm {
    reply: String,
    seen: Mutex<Vec<GenerateRequest>>,
}

#[async_trait::async_trait]
impl LlmService for FakeLlm {
    async fn generate(&self, req: GenerateRequest) -> anyhow::Result<GenerateResponse> {
        self.seen.lock().unwrap().push(req);
        Ok(GenerateResponse {
            text: self.reply.clone(),
            prompt_tokens: 0,
            completion_tokens: 0,
        })
    }
    async fn embed(&self, _req: EmbedRequest) -> anyhow::Result<EmbedResponse> {
        anyhow::bail!("unused")
    }
}

fn oracle(reply: &str) -> (Arc<FakeLlm>, LlmOracle) {
    let llm = Arc::new(FakeLlm {
        reply: reply.into(),
        seen: Mutex::new(vec![]),
    });
    (llm.clone(), LlmOracle::new(llm))
}

#[test]
fn solo_turn_is_question_then_guess_or_skip() {
    let mut g = SoloGame::new(hand());
    assert_eq!(g.guess("Thor", true), Err(SoloError::AskFirst));
    g.ask("Am I a villain?").unwrap();
    assert_eq!(g.ask("Again?"), Err(SoloError::AlreadyAsked));
    assert_eq!(g.guess("Loki", false), Ok(false));
    assert_eq!(g.turns, 1);
    g.hint().unwrap();
    g.skip().unwrap();
    g.assist = true;
    g.ask("What do I carry?").unwrap();
    g.ask("And what else?").unwrap();
    assert_eq!(g.guess("Thor", true), Ok(true));
    assert_eq!(g.ask("?"), Err(SoloError::Over));
}

#[test]
fn hints_skip_the_opening_clue_and_run_out() {
    let mut g = SoloGame::new(hand());
    assert_eq!(g.hint().unwrap(), "Wields a hammer");
    g.skip().unwrap();
    assert_eq!(g.hint().unwrap(), "Has a brother");
    g.skip().unwrap();
    assert_eq!(g.hint(), Err(SoloError::NoHintsLeft));
}

#[test]
fn oracle_answers_are_parsed_and_never_name_the_character() {
    let h = hand();
    assert_eq!(
        parse_oracle_answer(r#"{"answer":"yes","note":"x"}"#, &h, false).unwrap(),
        Answer::Yes
    );
    assert_eq!(
        parse_oracle_answer(r#"sure: {"answer":"No"}"#, &h, false).unwrap(),
        Answer::No
    );
    let Answer::Words(w) = parse_oracle_answer(r#"{"answer":"not yes/no"}"#, &h, false).unwrap()
    else {
        panic!()
    };
    assert!(w.contains("yes or no"));
    let Answer::Words(w) = parse_oracle_answer(
        r#"{"answer":"yes","note":"Thor Odinson swings Mjolnir."}"#,
        &h,
        true,
    )
    .unwrap() else {
        panic!()
    };
    assert!(!w.to_lowercase().contains("thor"), "{w}");
    assert!(parse_oracle_answer("no json", &h, false).is_err());
    assert_eq!(scrub("THOR is great", &h), "this character is great");
}

#[tokio::test]
async fn llm_oracle_sends_the_character_and_parses_reply() {
    let (llm, o) = oracle(r#"{"answer":"sort of","note":"Kind of."}"#);
    let a = o.answer(&hand(), "Am I human?", false).await.unwrap();
    assert_eq!(a, Answer::SortOf);
    let req = &llm.seen.lock().unwrap()[0];
    assert!(req.messages[0].content.contains("\"Thor\""));
    assert_eq!(req.messages[1].content, "Am I human?");
}

#[tokio::test]
async fn guesses_match_locally_then_ask_the_llm() {
    let h = hand();
    assert!(judge_guess(&h, "thor", None).await);
    assert!(!judge_guess(&h, "Tohr", None).await);
    let (_, yes) = oracle(r#"{"match": true}"#);
    assert!(judge_guess(&h, "Tohr", Some(&yes as &dyn Oracle)).await);
    let (_, no) = oracle(r#"{"match":false}"#);
    assert!(!judge_guess(&h, "Loki", Some(&no as &dyn Oracle)).await);
}
