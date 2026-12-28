// SPDX-License-Identifier: Apache-2.0
//! How the work of a tool is taken back, on its note: the tool that does it, and where each of its inputs comes from.

use std::collections::BTreeMap;

use ever_pinler_core::name::ToolName;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The call that takes back what a call of the tool did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Undo {
    /// The tool of the same module that does it.
    pub tool: ToolName,
    /// Its inputs that differ from those of the call. Any other comes from the input of the same name, such as the
    /// project. A tool that takes something away gets every id from the answer, or the server does not start: the undo of
    /// a copy would take the original away.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub with: BTreeMap<String, UndoValue>,
}

/// Where an input of the call that takes something back comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UndoValue {
    /// A member of the answer, such as the id of what was made.
    Answer(String),
    /// Always the same, such as `false` for a schedule that is turned off again.
    Fixed(Value),
}

impl Undo {
    /// Takes it back with this tool of the same module.
    #[must_use]
    pub const fn by(tool: ToolName) -> Self {
        Self {
            tool,
            with: BTreeMap::new(),
        }
    }

    /// Gives this input a member of the answer.
    #[must_use]
    pub fn answer(mut self, input: impl Into<String>, member: impl Into<String>) -> Self {
        let value = UndoValue::Answer(member.into());
        self.with.insert(input.into(), value);
        self
    }

    /// Gives this input always the same value.
    #[must_use]
    pub fn fixed(mut self, input: impl Into<String>, value: impl Into<Value>) -> Self {
        let value = UndoValue::Fixed(value.into());
        self.with.insert(input.into(), value);
        self
    }

    /// The input of the call that takes it back, from the call it takes back and its answer. `takes` says which inputs
    /// the tool has. Nothing when the answer lacks a value or its list is empty: then there is nothing to take back.
    #[must_use]
    pub fn input(
        &self,
        takes: impl Fn(&str) -> bool,
        call: &Map<String, Value>,
        answer: &Value,
    ) -> Option<Map<String, Value>> {
        let shared = call.iter().filter(|(name, _)| takes(name));
        let mut input: Map<String, Value> = shared
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();
        for (name, value) in &self.with {
            let value = match value {
                UndoValue::Answer(member) => {
                    let is_nothing = |value: &Value| match value {
                        Value::Null => true,
                        Value::Array(list) => list.is_empty(),
                        _ => false,
                    };
                    let value = answer.get(member).filter(|value| !is_nothing(value));
                    value?.clone()
                }
                UndoValue::Fixed(value) => value.clone(),
            };
            input.insert(name.clone(), value);
        }
        Some(input)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn turned_off() -> Undo {
        Undo::by(ToolName::from_static("update_schedule"))
            .answer("scheduleId", "id")
            .fixed("enabled", false)
    }

    fn call() -> Map<String, Value> {
        let call = json!({ "projectId": "p-1", "capability": "ranks", "enabled": true });
        call.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn the_call_that_takes_it_back_names_what_was_made() {
        let takes = |name: &str| ["projectId", "scheduleId", "enabled"].contains(&name);
        let input = turned_off().input(takes, &call(), &json!({ "id": "s-1", "enabled": true }));
        let wanted = json!({ "projectId": "p-1", "scheduleId": "s-1", "enabled": false });
        assert_eq!(input.map(Value::Object), Some(wanted));
    }

    #[test]
    fn an_answer_without_the_id_cannot_be_taken_back() {
        for answer in [
            json!({}),
            json!({ "id": null }),
            json!({ "id": [] }),
            json!("done"),
        ] {
            assert_eq!(turned_off().input(|_| true, &call(), &answer), None);
        }
    }

    #[test]
    fn it_reads_back_as_it_was_written() {
        let undo = turned_off();
        let written = serde_json::to_value(&undo).expect("JSON");
        let wanted = json!({
            "tool": "update_schedule",
            "with": { "enabled": { "fixed": false }, "scheduleId": { "answer": "id" } },
        });
        assert_eq!(written, wanted);
        let back: Undo = serde_json::from_value(written).expect("the same");
        assert_eq!(back, undo);
        let alone = Undo::by(ToolName::from_static("resume_crawl"));
        let written = serde_json::to_value(alone).expect("JSON");
        assert_eq!(written, json!({ "tool": "resume_crawl" }));
    }
}
