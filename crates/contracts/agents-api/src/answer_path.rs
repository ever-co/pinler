// SPDX-License-Identifier: Apache-2.0
//! Where a value stands in the answer of a tool.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The longest path.
const LENGTH: usize = 200;

/// What stands behind a member whose entries are gone through one by one.
const EACH: &str = "[]";

/// The members that lead to a value in the answer of a tool, joined by dots: `id`, or `conversations[].id` for the id of
/// every entry of a list. An answer that is a list itself begins with `[]`.
///
/// ```
/// use ever_pinler_agents_api::AnswerPath;
/// let path = AnswerPath::parse("conversations[].id").unwrap();
/// let answer = serde_json::json!({ "conversations": [{ "id": "c-1" }, { "id": "c-2" }, {}] });
/// assert_eq!(path.texts(&answer), ["c-1", "c-2"]);
/// ```
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
pub struct AnswerPath(String);

/// A text that is no path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoAnswerPath(String);

impl std::fmt::Display for NoAnswerPath {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "`{}` must be names of members joined by dots, `[]` behind a list and a name at the end",
            self.0
        )
    }
}

impl std::error::Error for NoAnswerPath {}

/// One step on the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Part<'a> {
    /// The member, or nothing where the answer is the list.
    name: &'a str,
    /// Whether each entry of it is gone through.
    each: bool,
}

impl<'a> Part<'a> {
    fn of(text: &'a str) -> Self {
        match text.strip_suffix(EACH) {
            Some(name) => Self { name, each: true },
            None => Self {
                name: text,
                each: false,
            },
        }
    }

    /// Whether it can stand here.
    fn fits(self, is_first: bool, is_last: bool) -> bool {
        let is_name = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
        let has_name = !self.name.is_empty() && self.name.chars().all(is_name);
        let is_whole_answer = self.name.is_empty() && self.each && is_first;
        (has_name || is_whole_answer) && !(is_last && self.each)
    }
}

impl AnswerPath {
    /// Reads one.
    pub fn parse(text: impl Into<String>) -> Result<Self, NoAnswerPath> {
        let text = text.into();
        let count = text.split('.').count();
        let mut parts = text.split('.').enumerate();
        let fits = parts.all(|(at, part)| Part::of(part).fits(at == 0, at + 1 == count));
        if fits && text.len() <= LENGTH {
            return Ok(Self(text));
        }
        Err(NoAnswerPath(text))
    }

    /// The written form.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Every text that stands there, in the order of the answer. A number counts as its digits.
    #[must_use]
    pub fn texts(&self, answer: &serde_json::Value) -> Vec<String> {
        let mut found = Vec::new();
        self.visit(answer, &mut |value| {
            found.extend(as_text(value));
        });
        found
    }

    /// Takes every record out of the answer that `stays` says no to: the entry of the innermost list that holds it. The
    /// answer says how many went. Nothing when a record that has to go stands in no list: then the whole answer has to go.
    ///
    /// An entry without the value goes too, because nobody can say what it is.
    pub fn keep(
        &self,
        answer: &mut serde_json::Value,
        stays: &dyn Fn(&str) -> bool,
    ) -> Option<usize> {
        let parts: Vec<Part<'_>> = self.0.split('.').map(Part::of).collect();
        keep_in(&parts, answer, stays)
    }

    fn visit(&self, answer: &serde_json::Value, seen: &mut dyn FnMut(&serde_json::Value)) {
        let parts: Vec<Part<'_>> = self.0.split('.').map(Part::of).collect();
        visit_in(&parts, answer, seen);
    }
}

/// A text, or a number as its digits.
fn as_text(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(text) => Some(text.clone()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn visit_in(
    parts: &[Part<'_>],
    value: &serde_json::Value,
    seen: &mut dyn FnMut(&serde_json::Value),
) {
    let Some((part, rest)) = parts.split_first() else {
        return seen(value);
    };
    let there = if part.name.is_empty() {
        Some(value)
    } else {
        value.get(part.name)
    };
    let Some(there) = there else {
        return;
    };
    if !part.each {
        return visit_in(rest, there, seen);
    }
    for entry in there.as_array().into_iter().flatten() {
        visit_in(rest, entry, seen);
    }
}

fn keep_in(
    parts: &[Part<'_>],
    value: &mut serde_json::Value,
    stays: &dyn Fn(&str) -> bool,
) -> Option<usize> {
    let Some((part, rest)) = parts.split_first() else {
        let stays = as_text(value).is_some_and(|text| stays(&text));
        return stays.then_some(0);
    };
    let there = if part.name.is_empty() {
        Some(value)
    } else {
        value.get_mut(part.name)
    };
    if !part.each {
        return keep_in(rest, there?, stays);
    }
    // A list that is not there holds nothing that has to go.
    let Some(entries) = there.and_then(serde_json::Value::as_array_mut) else {
        return Some(0);
    };
    let mut gone = 0;
    entries.retain_mut(|entry| {
        let inside = keep_in(rest, entry, stays);
        gone += inside.unwrap_or(1);
        inside.is_some()
    });
    Some(gone)
}

impl TryFrom<String> for AnswerPath {
    type Error = NoAnswerPath;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(text)
    }
}

impl From<AnswerPath> for String {
    fn from(path: AnswerPath) -> Self {
        path.0
    }
}

impl std::fmt::Display for AnswerPath {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn path(text: &str) -> AnswerPath {
        AnswerPath::parse(text).expect("a path")
    }

    #[test]
    fn a_path_names_members_and_ends_with_one() {
        for good in ["id", "a.b_c", "items[].id", "[].id", "groups[].items[].url"] {
            assert_eq!(path(good).as_str(), good);
        }
        for wrong in [
            "",
            ".",
            "id.",
            "items[]",
            "[]",
            "a.[].id",
            "a b",
            "items[0].id",
            "a[][].b",
        ] {
            let refused = AnswerPath::parse(wrong).expect_err("no path");
            assert!(refused.to_string().contains("joined by dots"), "{wrong}");
        }
        assert!(AnswerPath::parse("a".repeat(LENGTH + 1)).is_err());
    }

    #[test]
    fn a_record_out_of_reach_goes_with_its_entry_and_is_counted() {
        let mut answer = json!({
            "total": 4,
            "items": [{ "id": "1", "text": "ours" }, { "id": "2", "text": "theirs" }, { "text": "whose?" }, { "id": 3 }],
        });
        let gone = path("items[].id").keep(&mut answer, &|id| id == "1" || id == "3");
        assert_eq!(gone, Some(2), "one of others and one without an id");
        let left = json!({ "total": 4, "items": [{ "id": "1", "text": "ours" }, { "id": 3 }] });
        assert_eq!(answer, left);
    }

    #[test]
    fn a_single_record_out_of_reach_takes_the_whole_answer() {
        let ours = |id: &str| id == "1";
        let mut answer = json!({ "id": "2", "text": "theirs" });
        assert_eq!(path("id").keep(&mut answer, &ours), None);
        assert_eq!(path("id").keep(&mut json!({ "id": "1" }), &ours), Some(0));
        assert_eq!(
            path("id").keep(&mut json!({}), &ours),
            None,
            "nobody knows whose it is"
        );
        assert_eq!(path("items[].id").keep(&mut json!({}), &ours), Some(0));
    }

    #[test]
    fn a_list_in_a_list_loses_only_what_has_to_go() {
        let mut answer = json!([{ "of": [{ "id": "1" }, { "id": "2" }] }, { "of": [] }]);
        let gone = path("[].of[].id").keep(&mut answer, &|id| id == "1");
        assert_eq!(gone, Some(1));
        assert_eq!(answer, json!([{ "of": [{ "id": "1" }] }, { "of": [] }]));
        assert_eq!(path("[].of[].id").texts(&answer), ["1"]);
    }
}
