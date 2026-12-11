//! LLM "is this message about blue?" classifier. Decides *whether*, never *what to say*.

use anyhow::Context as _;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use starbunk::llm::{GenerateRequest, LlmMessage, LlmService, OutputFormat, ResponseSchema};
use std::sync::Arc;

pub const CLASSIFIER_PROMPT: &str = r#"You are a strict classifier for a Discord bot. Decide whether the user's message is about BLUE.

Say is_blue=true (kind "color") for the colour blue, including shades (navy, cyan, cerulean, azure, teal-as-blue, sky blue) and indirect colour references ("the colour of the sky", the Smurfs).
Say is_blue=true (kind "job") for Blue Mage, the Final Fantasy job that learns enemy skills.
Say is_blue=false with kind "other" for the mood ("feeling blue", "singing the blues") and puns.
Say is_blue=false with kind "none" for everything else, including words that merely contain blue: bluetooth, blueprint, blueberry, and homophones such as "blew it".

Examples:
"my car is a deep navy" -> {"is_blue":true,"kind":"color","confidence":0.9}
"the Smurfs live in a village" -> {"is_blue":true,"kind":"color","confidence":0.8}
"I learned Ultros's skill on my mage" -> {"is_blue":true,"kind":"job","confidence":0.85}
"I'm feeling blue today" -> {"is_blue":false,"kind":"other","confidence":0.9}
"my bluetooth keeps disconnecting" -> {"is_blue":false,"kind":"none","confidence":0.95}
"I made a blueprint of the shed" -> {"is_blue":false,"kind":"none","confidence":0.95}
"I ate blueberry pancakes" -> {"is_blue":false,"kind":"none","confidence":0.9}
"man I totally blew it" -> {"is_blue":false,"kind":"none","confidence":0.95}

Reply with ONLY a JSON object: {"is_blue": bool, "kind": "color"|"job"|"other"|"none", "confidence": number between 0 and 1}."#;

pub const VERDICT_SCHEMA: &str = r#"{"type":"object","properties":{"is_blue":{"type":"boolean"},"kind":{"type":"string","enum":["color","job","other","none"]},"confidence":{"type":"number"}},"required":["is_blue","kind","confidence"]}"#;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Color,
    Job,
    Other,
    #[default]
    None,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Verdict {
    pub is_blue: bool,
    pub kind: Kind,
    pub confidence: f32,
}

impl Verdict {
    /// D2: `other` (mood/puns) is never blue, whatever `is_blue` says.
    pub fn counts_as_blue(&self) -> bool {
        self.is_blue && self.kind != Kind::Other
    }
}

#[async_trait]
pub trait BlueClassifier: Send + Sync {
    async fn classify(&self, text: &str) -> anyhow::Result<Verdict>;
}

fn strip_think(raw: &str) -> &str {
    match raw.rfind("</think>") {
        Some(i) => &raw[i + "</think>".len()..],
        None => raw,
    }
}

fn finish(mut v: Verdict) -> Verdict {
    v.confidence = if v.confidence.is_nan() {
        0.0
    } else {
        v.confidence.clamp(0.0, 1.0)
    };
    v
}

/// Distinguishes unparseable model output from transport errors.
#[derive(Debug)]
pub struct ParseError;

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("unparseable classifier output")
    }
}

impl std::error::Error for ParseError {}

/// Strict JSON first; else the first `{…}` block; else error.
pub fn parse_verdict(raw: &str) -> anyhow::Result<Verdict> {
    let body = strip_think(raw).trim();
    if let Ok(v) = serde_json::from_str::<Verdict>(body) {
        return Ok(finish(v));
    }
    if let (Some(a), Some(b)) = (body.find('{'), body.rfind('}')) {
        if a < b {
            if let Ok(v) = serde_json::from_str::<Verdict>(&body[a..=b]) {
                return Ok(finish(v));
            }
        }
    }
    Err(ParseError.into())
}

pub struct OllamaBlueClassifier {
    llm: Arc<dyn LlmService>,
    model: String,
}

impl std::fmt::Debug for OllamaBlueClassifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OllamaBlueClassifier")
            .field("model", &self.model)
            .finish()
    }
}

impl OllamaBlueClassifier {
    pub fn new(llm: Arc<dyn LlmService>, model: String) -> Self {
        Self { llm, model }
    }

    pub fn build_request(&self, text: &str) -> GenerateRequest {
        let mut req = GenerateRequest::new(vec![
            LlmMessage::system(CLASSIFIER_PROMPT),
            LlmMessage::user(text),
        ]);
        req.model = Some(self.model.clone());
        req.temperature = Some(0.0);
        req.expected_output = ResponseSchema {
            format: OutputFormat::Json,
            json_schema: Some(VERDICT_SCHEMA.to_string()),
            allowed_choices: vec![],
        };
        req
    }
}

#[async_trait]
impl BlueClassifier for OllamaBlueClassifier {
    async fn classify(&self, text: &str) -> anyhow::Result<Verdict> {
        let resp = self
            .llm
            .generate(self.build_request(text))
            .await
            .context("classifier llm call failed")?;
        parse_verdict(&resp.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starbunk::llm::{EmbedRequest, EmbedResponse, GenerateResponse};

    #[test]
    fn strict_json() {
        let v = parse_verdict(r#"{"is_blue":true,"kind":"color","confidence":0.9}"#).unwrap();
        assert_eq!(
            v,
            Verdict {
                is_blue: true,
                kind: Kind::Color,
                confidence: 0.9
            }
        );
    }

    #[test]
    fn json_in_prose_and_fences() {
        let v = parse_verdict(
            "Sure!\n```json\n{\"is_blue\":true,\"kind\":\"job\",\"confidence\":0.7}\n```",
        )
        .unwrap();
        assert!(v.is_blue);
        assert_eq!(v.kind, Kind::Job);
    }

    #[test]
    fn think_preamble_is_dropped() {
        let v = parse_verdict("<think>maybe {\"is_blue\":false} hmm</think>{\"is_blue\":true,\"kind\":\"color\",\"confidence\":0.8}").unwrap();
        assert!(v.is_blue);
    }

    #[test]
    fn missing_fields_default() {
        let v = parse_verdict("{}").unwrap();
        assert_eq!(
            v,
            Verdict {
                is_blue: false,
                kind: Kind::None,
                confidence: 0.0
            }
        );
        assert!(!parse_verdict(r#"{"kind":"color"}"#).unwrap().is_blue);
    }

    #[test]
    fn confidence_clamped() {
        assert_eq!(
            parse_verdict(r#"{"is_blue":true,"confidence":1.7}"#)
                .unwrap()
                .confidence,
            1.0
        );
        assert_eq!(
            parse_verdict(r#"{"is_blue":true,"confidence":-2}"#)
                .unwrap()
                .confidence,
            0.0
        );
    }

    #[test]
    fn garbage_is_error() {
        for g in ["", "I think yes", "{not json}", "}{", "<think>x</think>"] {
            assert!(parse_verdict(g).is_err(), "{g:?}");
        }
    }

    #[test]
    fn other_is_never_blue() {
        let v = Verdict {
            is_blue: true,
            kind: Kind::Other,
            confidence: 1.0,
        };
        assert!(!v.counts_as_blue());
        assert!(Verdict {
            is_blue: true,
            kind: Kind::Color,
            confidence: 0.1
        }
        .counts_as_blue());
        assert!(!Verdict {
            is_blue: false,
            kind: Kind::Color,
            confidence: 1.0
        }
        .counts_as_blue());
    }

    struct FakeLlm(String);
    #[async_trait]
    impl LlmService for FakeLlm {
        async fn generate(&self, req: GenerateRequest) -> anyhow::Result<GenerateResponse> {
            assert_eq!(req.temperature, Some(0.0));
            assert!(matches!(req.expected_output.format, OutputFormat::Json));
            assert!(req.expected_output.json_schema.is_some());
            assert_eq!(req.model.as_deref(), Some("m"));
            Ok(GenerateResponse {
                text: self.0.clone(),
                prompt_tokens: 0,
                completion_tokens: 0,
            })
        }
        async fn embed(&self, _: EmbedRequest) -> anyhow::Result<EmbedResponse> {
            unimplemented!()
        }
    }

    #[tokio::test]
    async fn ollama_classifier_requests_json_and_parses() {
        let c = OllamaBlueClassifier::new(
            Arc::new(FakeLlm(
                r#"{"is_blue":true,"kind":"color","confidence":0.95}"#.into(),
            )),
            "m".into(),
        );
        assert!(c
            .classify("the sky is blue-ish")
            .await
            .unwrap()
            .counts_as_blue());
    }

    #[test]
    fn schema_and_prompt_are_valid() {
        serde_json::from_str::<serde_json::Value>(VERDICT_SCHEMA).unwrap();
        for w in [
            "bluetooth",
            "blueprint",
            "blueberry",
            "feeling blue",
            "blew it",
            "navy",
            "Smurfs",
            "Blue Mage",
        ] {
            assert!(CLASSIFIER_PROMPT.contains(w), "{w}");
        }
    }
}
