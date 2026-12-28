// SPDX-License-Identifier: Apache-2.0
//! A decision that is a person's, on the note of the tool that records it: the words they read before their yes, and
//! where the values stand that say what they decide.

use ever_pinler_core::name::ToolName;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What a path starts with when it leads into the input of the call.
const INPUT: &str = "input.";

/// A decision only a person takes, such as an approval. An agent that works for a person never takes it for them: the
/// call waits for their yes, whatever the marks of the tool say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Decision {
    /// What a yes does, in the words the person reads before it.
    pub words: String,
    /// The tool of the same module that reads what is decided, from the inputs both take.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_by: Option<ToolName>,
    /// The values the person sees with the words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shows: Vec<ShownValue>,
    /// The member with the hash of the version a yes covers. The input of the call and the answer of the reading tool
    /// both carry it, and nobody is asked, and nothing runs, unless they are the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// Where a value stands that a person sees before they decide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ShownValue {
    /// What it is, such as `Destination`.
    pub label: String,
    /// The members that lead to it in the answer of the reading tool, or after `input.` in the input of the call,
    /// joined by dots. `fields[]` goes into every entry of a list, `targets[state=proposed]` into those whose member
    /// has that text, `items[id=input.itemId]` into the one the call names. An answer that is a list begins with `[`.
    pub path: String,
}

/// A value, or the values of a list, as a person sees them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    /// What it is.
    pub label: String,
    /// The values, in their order.
    pub values: Vec<String>,
}

impl Decision {
    /// A decision whose yes does what these words say.
    #[must_use]
    pub fn new(words: impl Into<String>) -> Self {
        Self {
            words: words.into(),
            read_by: None,
            shows: Vec::new(),
            version: None,
        }
    }

    /// Reads what is decided with this tool of the same module.
    #[must_use]
    pub fn read_by(mut self, reader: ToolName) -> Self {
        self.read_by = Some(reader);
        self
    }

    /// Shows the value at this path.
    #[must_use]
    pub fn shows(mut self, label: impl Into<String>, path: impl Into<String>) -> Self {
        self.shows.push(ShownValue {
            label: label.into(),
            path: path.into(),
        });
        self
    }

    /// Covers only the version whose hash the input of the call and the answer of the reading tool both carry here, so
    /// nothing beyond the shown values can differ unseen.
    #[must_use]
    pub fn version(mut self, member: impl Into<String>) -> Self {
        self.version = Some(member.into());
        self
    }

    /// Whether the call is about the version that was read. A decision without a version is.
    #[must_use]
    pub fn is_of_version(&self, input: &Value, answer: Option<&Value>) -> bool {
        let Some(member) = &self.version else {
            return true;
        };
        let asked = input.get(member).and_then(Value::as_str);
        let read = answer.and_then(|answer| answer.get(member));
        asked.is_some() && asked == read.and_then(Value::as_str)
    }

    /// What the person sees, from the input of the call and the answer of the reading tool. A value that is not there
    /// is left out.
    #[must_use]
    pub fn seen(&self, input: &Value, answer: Option<&Value>) -> Vec<Seen> {
        let shown = self.shows.iter().map(|shown| {
            let values = match shown.input() {
                Some(path) => values_at(input, path, input),
                None => {
                    answer.map_or_else(Vec::new, |answer| values_at(answer, &shown.path, input))
                }
            };
            Seen {
                label: shown.label.clone(),
                values,
            }
        });
        shown.filter(|seen| !seen.values.is_empty()).collect()
    }

    /// Whether the answer of the reading tool holds a value the person sees.
    #[must_use]
    pub fn is_read(&self, input: &Value, answer: Option<&Value>) -> bool {
        let mut read = self.shows.iter().filter(|shown| shown.input().is_none());
        answer.is_some_and(|answer| {
            read.any(|shown| !values_at(answer, &shown.path, input).is_empty())
        })
    }
}

impl From<&str> for Decision {
    fn from(words: &str) -> Self {
        Self::new(words)
    }
}

impl ShownValue {
    /// The path in the input of the call, when it leads there.
    #[must_use]
    pub fn input(&self) -> Option<&str> {
        self.path.strip_prefix(INPUT)
    }

    /// The values of the call that choose the entry of a list.
    pub fn chosen_by(&self) -> impl Iterator<Item = &str> {
        let wanted = self.path.split('[').skip(1);
        wanted.filter_map(|wanted| {
            wanted
                .split(']')
                .next()?
                .split_once('=')?
                .1
                .strip_prefix(INPUT)
        })
    }
}

/// The values at a path. `input` is the call, for an entry of a list the call chooses.
fn values_at(value: &Value, path: &str, input: &Value) -> Vec<String> {
    let mut found = vec![value];
    for part in parts_of(path) {
        let (name, wanted) = match part.split_once('[') {
            Some((name, wanted)) => (name, Some(wanted.trim_end_matches(']'))),
            None => (part, None),
        };
        let members = found.into_iter().filter_map(|value| match name {
            "" => Some(value),
            name => value.get(name),
        });
        found = match wanted {
            Some(wanted) => members
                .flat_map(|list| entries(list, wanted, input))
                .collect(),
            None => members.collect(),
        };
    }
    found.into_iter().filter_map(text_of).collect()
}

/// The members of a path. A dot between brackets belongs to the value that chooses an entry.
fn parts_of(path: &str) -> impl Iterator<Item = &str> {
    let mut is_inside = false;
    path.split(move |letter| {
        match letter {
            '[' => is_inside = true,
            ']' => is_inside = false,
            _ => {}
        }
        letter == '.' && !is_inside
    })
}

/// The entries of a list, or those whose member has the wanted text, or one of the texts the call gives there.
fn entries<'a>(list: &'a Value, wanted: &str, input: &Value) -> Vec<&'a Value> {
    let all = list.as_array().into_iter().flatten();
    let Some((member, text)) = wanted.split_once('=') else {
        return all.collect();
    };
    let wanted: Vec<&str> = match text.strip_prefix(INPUT) {
        Some(name) => match input.get(name) {
            Some(Value::Array(texts)) => texts.iter().filter_map(Value::as_str).collect(),
            text => text.and_then(Value::as_str).into_iter().collect(),
        },
        None => vec![text],
    };
    let text_of = |entry: &'a Value| entry.get(member).and_then(Value::as_str);
    all.filter(|entry| text_of(entry).is_some_and(|text| wanted.contains(&text)))
        .collect()
}

fn text_of(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => (!text.trim().is_empty()).then(|| text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(answer) => Some(if *answer { "yes" } else { "no" }.to_owned()),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_person_sees_the_values_of_the_answer_and_of_the_input() {
        let decision = Decision::new("Approves these.")
            .shows("Address", "input.url")
            .shows("Hours", "input.hours")
            .shows("Name", "destination.name")
            .shows("Proposed", "targets[state=proposed].name")
            .shows("Texts", "form.fields[].text")
            .shows("Free", "free")
            .shows("Gone", "destination.owner")
            .shows("Empty", "note")
            .shows("No text", "destination");
        let input = json!({ "url": "https://dir.example.com/a", "hours": 72 });
        let answer = json!({
            "destination": { "name": "Dev Picks" },
            "targets": [
                { "name": "One", "state": "proposed" },
                { "name": "Two", "state": "dropped" },
                { "name": "Three", "state": "proposed" },
            ],
            "form": { "fields": [{ "text": "A" }, {}, { "text": "B" }] },
            "free": true,
            "note": " ",
        });
        let seen = decision.seen(&input, Some(&answer));
        let seen: Vec<(&str, Vec<&str>)> = seen
            .iter()
            .map(|seen| {
                let values = seen.values.iter().map(String::as_str);
                (seen.label.as_str(), values.collect())
            })
            .collect();
        let expected = [
            ("Address", vec!["https://dir.example.com/a"]),
            ("Hours", vec!["72"]),
            ("Name", vec!["Dev Picks"]),
            ("Proposed", vec!["One", "Three"]),
            ("Texts", vec!["A", "B"]),
            ("Free", vec!["yes"]),
        ];
        assert_eq!(seen, expected);
    }

    #[test]
    fn the_call_chooses_the_entry_of_a_list() {
        let decision = Decision::new("Runs this watch now.")
            .shows("Watch", "items[id=input.itemId].name")
            .shows("Market", "items[id=input.itemId].markets[].name");
        let chosen: Vec<&str> = decision.shows[0].chosen_by().collect();
        assert_eq!(chosen, ["itemId"]);
        let answer = json!({ "items": [
            { "id": "a", "name": "Prices", "markets": [{ "name": "Spain" }] },
            { "id": "b", "name": "News", "markets": [{ "name": "Peru" }, { "name": "Chile" }] },
        ] });
        let seen = decision.seen(&json!({ "itemId": "b" }), Some(&answer));
        let values: Vec<&Vec<String>> = seen.iter().map(|seen| &seen.values).collect();
        assert_eq!(values, [&vec!["News"], &vec!["Peru", "Chile"]]);
        assert!(decision.is_read(&json!({ "itemId": "b" }), Some(&answer)));
        let both = decision.seen(&json!({ "itemId": ["a", "b"] }), Some(&answer));
        assert_eq!(both[0].values, ["Prices", "News"]);
        for call in [json!({ "itemId": "c" }), json!({})] {
            assert_eq!(decision.seen(&call, Some(&answer)), Vec::new());
            assert!(!decision.is_read(&call, Some(&answer)));
        }
        let a_list = Decision::new("Runs it.").shows("Watch", "[id=input.itemId].name");
        let seen = a_list.seen(&json!({ "itemId": "b" }), Some(&answer["items"]));
        assert_eq!(seen[0].values, ["News"]);
        let only_the_call = Decision::new("Adds it.").shows("Name", "input.name");
        assert!(!only_the_call.is_read(&json!({ "name": "A" }), Some(&answer)));
    }

    #[test]
    fn a_yes_covers_only_the_version_that_was_read() {
        let decision = Decision::new("Approves it.").version("contentHash");
        let asked = json!({ "contentHash": "0f" });
        let is_of = |input: &Value, answer: &Value| decision.is_of_version(input, Some(answer));
        assert!(is_of(&asked, &json!({ "contentHash": "0f" })));
        assert!(!is_of(&asked, &json!({ "contentHash": "1a" })));
        assert!(!is_of(&asked, &json!({})));
        assert!(!is_of(&json!({}), &json!({})), "no hash is no version");
        assert!(!decision.is_of_version(&asked, None));
        assert!(Decision::from("Approves it.").is_of_version(&json!({}), None));
    }

    #[test]
    fn without_an_answer_only_the_input_is_seen() {
        let decision = Decision::from("Approves it.")
            .shows("Name", "name")
            .shows("Decision", "input.decision");
        let seen = decision.seen(&json!({ "decision": "drop" }), None);
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].values, ["drop"]);
    }
}
