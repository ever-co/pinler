// SPDX-License-Identifier: Apache-2.0
//! The parts of an answer, in the order they came: texts, and the steps the model took between them.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

/// The longest result of a step that is kept and shown to the model again, in characters.
pub(crate) const LONGEST_RESULT: usize = 6_000;

/// One part of an answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = ChatPart)]
pub(crate) enum Part {
    /// Words of the model.
    Text {
        /// The words.
        text: String,
    },
    /// A tool the model called.
    Step(Step),
}

/// A tool the model called, with what came of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ChatStep)]
pub(crate) struct Step {
    /// What a person names it by when they say yes or no.
    pub(crate) id: Uuid,
    /// What the model named the call by.
    pub(crate) call: String,
    /// The tool.
    pub(crate) tool: String,
    /// The module of the tool, when it is one of this installation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub(crate) module: Option<String>,
    /// What the model gave the tool.
    pub(crate) input: Value,
    pub(crate) state: StepState,
    /// What the tool answered, or why it failed, cut to a length a model reads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub(crate) result: Option<String>,
    /// The pages of the app that show what it made or read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) links: Vec<Link>,
    /// The most it may cost, as its price said, for a step that waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub(crate) price: Option<String>,
    /// What the person decides with it, for a step that stands for their word.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub(crate) decision: Option<Box<Decided>>,
}

/// A decision of the person, as they see it before their yes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = ChatDecision)]
pub(crate) struct Decided {
    /// What a yes does.
    pub(crate) words: String,
    /// What it is about.
    pub(crate) shows: Vec<DecidedValue>,
    /// Why the person is asked, for a step that would run at once in another conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub(crate) because: Option<Because>,
}

/// Why a step waits that does not stand for the person's word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ChatDecisionBecause)]
pub(crate) enum Because {
    /// The conversation holds a text somebody outside wrote, so nothing changes without the person.
    OutsideText,
    /// It opens an address the person did not write and no answer named.
    UnknownAddress,
}

/// A value the person sees before their yes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = ChatDecisionValue)]
pub(crate) struct DecidedValue {
    /// What it is.
    pub(crate) label: String,
    /// The value, or the values of a list.
    pub(crate) values: Vec<String>,
}

/// How far a step is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ChatStepState)]
pub(crate) enum StepState {
    /// The tool runs.
    Running,
    /// It answered.
    Done,
    /// It failed; the result says why.
    Failed,
    /// It waits for the person's yes: it stands for their word, may cost money or changes what cannot be brought back,
    /// or a text from outside may have asked for it.
    Waiting,
    /// The person said no.
    Skipped,
}

/// A page of the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = ChatLink)]
pub(crate) struct Link {
    /// What the link says.
    pub(crate) label: String,
    /// Its address in the app, from `/`.
    pub(crate) href: String,
}

/// Cuts a text to `longest` characters, with a mark that more was there.
pub(crate) fn cut(text: &str, longest: usize) -> String {
    if text.chars().count() <= longest {
        return text.to_owned();
    }
    let kept: String = text.chars().take(longest).collect();
    format!("{kept}\n[cut: the result was longer]")
}

/// Every text of the parts, joined.
pub(crate) fn text_of(parts: &[Part]) -> String {
    let texts = parts.iter().filter_map(|part| match part {
        Part::Text { text } => Some(text.as_str()),
        Part::Step(_) => None,
    });
    texts.collect::<Vec<_>>().join("")
}

/// Adds words to the last text, or a new text after a step.
pub(crate) fn append_text(parts: &mut Vec<Part>, words: &str) {
    if words.is_empty() {
        return;
    }
    if let Some(Part::Text { text }) = parts.last_mut() {
        text.push_str(words);
        return;
    }
    parts.push(Part::Text {
        text: words.to_owned(),
    });
}

/// The step of this id.
pub(crate) fn step_mut(parts: &mut [Part], id: Uuid) -> Option<&mut Step> {
    parts.iter_mut().find_map(|part| match part {
        Part::Step(step) if step.id == id => Some(step),
        _ => None,
    })
}

/// Whether a step still waits for the person.
pub(crate) fn waits(parts: &[Part]) -> bool {
    parts
        .iter()
        .any(|part| matches!(part, Part::Step(step) if step.state == StepState::Waiting))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn words_join_the_last_text_and_a_step_starts_a_new_one() {
        let mut parts = Vec::new();
        append_text(&mut parts, "Look");
        append_text(&mut parts, "ing.");
        append_text(&mut parts, "");
        parts.push(Part::Step(step()));
        append_text(&mut parts, " Found it.");
        assert_eq!(parts.len(), 3);
        assert_eq!(text_of(&parts), "Looking. Found it.");
    }

    #[test]
    fn a_part_says_its_kind() {
        let text = serde_json::to_value(Part::Text {
            text: "Hi".to_owned(),
        })
        .expect("JSON");
        assert_eq!(text, json!({ "kind": "text", "text": "Hi" }));
        let written = serde_json::to_value(Part::Step(step())).expect("JSON");
        assert_eq!(written["kind"], "step");
        assert_eq!(written["state"], "waiting");
        assert!(written.get("links").is_none());
    }

    #[test]
    fn a_long_result_is_cut_with_a_mark() {
        assert_eq!(cut("short", 10), "short");
        assert_eq!(cut("abcdef", 3), "abc\n[cut: the result was longer]");
    }

    #[test]
    fn a_waiting_step_is_found_by_its_id() {
        let mut parts = vec![Part::Step(step())];
        assert!(waits(&parts));
        let id = Uuid::nil();
        let found = step_mut(&mut parts, id).expect("the step");
        found.state = StepState::Skipped;
        assert!(!waits(&parts));
    }

    fn step() -> Step {
        Step {
            id: Uuid::nil(),
            call: "call-1".to_owned(),
            tool: "run_tool".to_owned(),
            module: Some("toolbox".to_owned()),
            input: json!({ "toolId": "example" }),
            state: StepState::Waiting,
            result: None,
            links: Vec::new(),
            price: None,
            decision: None,
        }
    }
}
