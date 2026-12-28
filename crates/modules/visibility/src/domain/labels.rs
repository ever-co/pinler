// SPDX-License-Identifier: Apache-2.0
//! The intent and the buying stage of a prompt, as a model labels them: what the buyer wants from the answer, and how
//! far they are from buying.

use std::fmt::Write as _;

use ever_pinler_model_api::{ChatRequest, Message};
use serde::Deserialize;
use serde_json::{Value, json};

/// The most prompts one call labels.
pub(crate) const MOST_PER_CALL: usize = 100;
/// The most tokens of an answer: a short line per prompt.
const MOST_TOKENS: u32 = 4_000;

/// What the buyer wants from the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Intent {
    /// To understand a problem or a kind of product.
    Learn,
    /// To weigh named products, or to see a ranked list.
    Compare,
    /// One product for their case, or a check of one before buying.
    Choose,
    /// Help with a product they have.
    Use,
}

impl Intent {
    pub(crate) const ALL: [Self; 4] = [Self::Learn, Self::Compare, Self::Choose, Self::Use];

    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Learn => "learn",
            Self::Compare => "compare",
            Self::Choose => "choose",
            Self::Use => "use",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.key() == text)
    }
}

/// How far the buyer is from buying.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Stage {
    /// They are finding out that a problem has answers.
    Awareness,
    /// They weigh the ways and the products.
    Consideration,
    /// They are about to buy one.
    Decision,
    /// They have bought and use it.
    Retention,
}

impl Stage {
    pub(crate) const ALL: [Self; 4] = [
        Self::Awareness,
        Self::Consideration,
        Self::Decision,
        Self::Retention,
    ];

    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Awareness => "awareness",
            Self::Consideration => "consideration",
            Self::Decision => "decision",
            Self::Retention => "retention",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|one| one.key() == text)
    }
}

/// The labels of the prompt at a place of the list the model was given, counted from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Labelled {
    pub(crate) place: usize,
    pub(crate) intent: Intent,
    pub(crate) stage: Stage,
}

/// The question to the model: the guide, then the prompts in numbered lines.
pub(crate) fn request(brand: &str, prompts: &[&str], model: Option<&str>) -> ChatRequest {
    let instructions = "You label the questions buyers ask answer engines. Reply with JSON only, in the given schema, \
         with one label for each numbered question. Intent: learn when the buyer wants to understand a problem or a \
         kind of product; compare when they weigh named products or ask for a ranked list; choose when they want one \
         product named for their case, or check one before buying; use when they already have the product. Stage: \
         awareness when they find out that the problem has answers; consideration when they weigh the ways and the \
         products; decision when they are about to buy; retention when they have bought.";
    let mut question = format!("The questions are tracked for the brand \"{brand}\".\n");
    for (place, text) in prompts.iter().enumerate() {
        let line = text.replace(['\r', '\n'], " ");
        let _ = writeln!(question, "{}. {line}", place + 1);
    }
    let messages = vec![Message::system(instructions), Message::user(question)];
    let request = ChatRequest::new(messages, MOST_TOKENS).schema(schema());
    match model {
        Some(model) => request.model(model),
        None => request,
    }
}

/// The shape the answer must have.
pub(crate) fn schema() -> Value {
    let keys = |all: &[&str]| json!({ "type": "string", "enum": all });
    let intents: Vec<&str> = Intent::ALL.iter().map(|one| one.key()).collect();
    let stages: Vec<&str> = Stage::ALL.iter().map(|one| one.key()).collect();
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["labels"],
        "properties": {
            "labels": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["n", "intent", "stage"],
                    "properties": {
                        "n": { "type": "integer", "minimum": 1 },
                        "intent": keys(&intents),
                        "stage": keys(&stages),
                    },
                },
            },
        },
    })
}

#[derive(Debug, Deserialize)]
struct Answer {
    labels: Vec<Value>,
}

#[derive(Debug, Deserialize)]
struct Line {
    n: usize,
    intent: String,
    stage: String,
}

/// The labels of an answer for a list of `count` prompts. A line with a place outside the list, an unknown label or a
/// place labelled before is left out, so its prompt stays to be labelled.
pub(crate) fn read(text: &str, count: usize) -> Vec<Labelled> {
    let trimmed = text.trim();
    let inner = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .and_then(|rest| rest.strip_suffix("```"))
        .unwrap_or(trimmed);
    let Ok(answer) = serde_json::from_str::<Answer>(inner) else {
        return Vec::new();
    };
    let mut read: Vec<Labelled> = Vec::new();
    for value in answer.labels {
        let Ok(line) = serde_json::from_value::<Line>(value) else {
            continue;
        };
        let (Some(intent), Some(stage)) = (Intent::parse(&line.intent), Stage::parse(&line.stage))
        else {
            continue;
        };
        let inside = (1..=count).contains(&line.n);
        let seen = read.iter().any(|one| one.place == line.n);
        if inside && !seen {
            read.push(Labelled {
                place: line.n,
                intent,
                stage,
            });
        }
    }
    read
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_numbers_the_prompts_on_lines_of_their_own() {
        let asked = request(
            "Harbor Cafe",
            &["Where to eat\nnear the port?", "Harbor Cafe opening hours"],
            Some("small"),
        );
        assert_eq!(asked.model.as_deref(), Some("small"));
        let question = &asked.messages[1].content;
        assert!(question.contains("\"Harbor Cafe\""));
        assert!(
            question.contains("1. Where to eat near the port?\n2. Harbor Cafe opening hours\n")
        );
        assert!(asked.schema.is_some());
    }

    #[test]
    fn an_answer_is_read_line_by_line_and_wrong_lines_are_left_out() {
        let answer = r#"```json
{"labels": [
  {"n": 1, "intent": "compare", "stage": "consideration"},
  {"n": 2, "intent": "buy", "stage": "decision"},
  {"n": 3, "intent": "use", "stage": "retention"},
  {"n": 3, "intent": "learn", "stage": "awareness"},
  {"n": 9, "intent": "learn", "stage": "awareness"},
  {"n": "4", "intent": "learn", "stage": "awareness"}
]}
```"#;
        let labels = read(answer, 4);
        assert_eq!(
            labels,
            vec![
                Labelled {
                    place: 1,
                    intent: Intent::Compare,
                    stage: Stage::Consideration,
                },
                Labelled {
                    place: 3,
                    intent: Intent::Use,
                    stage: Stage::Retention,
                },
            ]
        );
        assert_eq!(read("I cannot label these.", 4), Vec::new());
    }

    #[test]
    fn every_label_reads_back_from_its_key() {
        for intent in Intent::ALL {
            assert_eq!(Intent::parse(intent.key()), Some(intent));
        }
        for stage in Stage::ALL {
            assert_eq!(Stage::parse(stage.key()), Some(stage));
        }
        assert_eq!(Intent::parse("Learn"), None);
    }
}
