// SPDX-License-Identifier: Apache-2.0
//! One field of a node, and the finding about it.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ever_pinler_page_rule_api::{Advice, Finding};
use ever_pinler_research_provider_api::{Observation, Observed, Priority};
use ever_pinler_text_rules::characters::trim;
use serde_json::{Map, Value, json};
use sha2::{Digest as _, Sha256};

/// How many characters of a text are shown.
pub(crate) const PREVIEW: usize = 160;

/// A place in the structured data of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    /// The number of the block, counted from 1.
    pub(crate) block: usize,
    /// The way to the node inside the block, with a slash before each step.
    pub(crate) pointer: String,
}

impl Place {
    /// The place of a member or an item of this one.
    pub(crate) fn step(&self, name: impl std::fmt::Display) -> Self {
        Self {
            block: self.block,
            pointer: format!("{}/{name}", self.pointer),
        }
    }
}

/// How a field stands on its node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum State {
    Absent,
    Empty,
    /// It is there, and what it holds is told by the nodes below it.
    Declared,
    /// It holds a text. The start of it, and whether there is more.
    Text {
        preview: String,
        is_cut: bool,
    },
    /// It holds something else than a text.
    NotRead,
}

impl State {
    pub(crate) fn of(value: Option<&Value>, is_text: bool) -> Self {
        let Some(value) = value else {
            return Self::Absent;
        };
        let is_empty = match value {
            Value::Null => true,
            Value::String(text) => trim(text).is_empty(),
            Value::Array(items) => items.is_empty(),
            _ => false,
        };
        match value {
            _ if is_empty => Self::Empty,
            _ if !is_text => Self::Declared,
            Value::String(text) => {
                let mut signs = trim(text).chars();
                let shown = signs.by_ref().take(PREVIEW);
                let preview = shown
                    .map(|sign| if sign == '\0' { '\u{fffd}' } else { sign })
                    .collect();
                Self::Text {
                    preview,
                    is_cut: signs.next().is_some(),
                }
            }
            _ => Self::NotRead,
        }
    }

    const fn word(&self) -> &'static str {
        match self {
            Self::Absent => "absent on node",
            Self::Empty => "empty",
            Self::Declared => "declared",
            Self::Text { .. } => "text observed",
            Self::NotRead => "uninspected value",
        }
    }

    pub(crate) const fn is_missing(&self) -> bool {
        matches!(self, Self::Absent | Self::Empty)
    }
}

/// A field that was looked at.
pub(crate) struct Field<'a> {
    pub(crate) node: &'a Map<String, Value>,
    /// Where the node stands.
    pub(crate) at: &'a Place,
    /// The type of the node.
    pub(crate) kind: &'a str,
    pub(crate) name: &'a str,
    pub(crate) state: State,
    /// The name of the node this one belongs to.
    pub(crate) parent: Option<&'a str>,
}

impl Field<'_> {
    /// Where its value stands, or its node when it has none.
    pub(crate) fn place(&self) -> Place {
        match self.state {
            State::Absent => self.at.clone(),
            _ => self.at.step(self.name),
        }
    }

    /// Whether the node has an id. Another node can describe the same thing, so a missing field proves nothing then.
    pub(crate) fn is_identified(&self) -> bool {
        self.node.contains_key("@id")
    }

    pub(crate) fn finding(&self) -> Finding {
        let place = self.place();
        let is_missing = self.state.is_missing();
        let is_comparable = self.state != State::NotRead && !(is_missing && self.is_identified());
        let (value, is_cut) = match &self.state {
            State::Text { preview, is_cut } => (preview.clone(), *is_cut),
            state => (state.word().to_owned(), false),
        };
        let details = [
            ("block", json!(place.block)),
            ("pointer", json!(place.pointer)),
            ("nodePointer", json!(self.at.pointer)),
            ("entityType", json!(self.kind)),
            ("property", json!(self.name)),
            ("state", json!(self.state.word())),
            ("truncated", json!(is_cut)),
            ("comparisonScope", json!(self.scope())),
            ("comparable", json!(is_comparable)),
        ];
        Finding {
            observation: Observation {
                kind: "structured-page-field".to_owned(),
                label: format!("{} {}", self.kind, self.name),
                value: Some(Observed::Text(value)),
                url: None,
                details: Some(
                    details
                        .map(|(name, value)| (name.to_owned(), value))
                        .into_iter()
                        .collect(),
                ),
            },
            action: (is_missing && !self.is_identified()).then(|| self.advice()),
        }
    }

    fn advice(&self) -> Advice {
        let node = match self.at.pointer.as_str() {
            "" => "(root)",
            pointer => pointer,
        };
        Advice {
            title: format!("Review {} {}", self.kind, self.name),
            reason: format!(
                "JSON-LD block {}, node {node}, records {} as {}. Check the source markup against the published page.",
                self.at.block,
                self.name,
                self.state.word()
            ),
            priority: Some(Priority::Low),
        }
    }

    /// What makes this field the same one in a later audit: its place, and the thing it speaks about as a hash.
    fn scope(&self) -> String {
        let named = |name: &str| match self.node.get(name) {
            Some(Value::String(text)) => Some(text.as_str()),
            _ => None,
        };
        let subjects = [
            named("@id"),
            named("name").filter(|_| self.name != "name"),
            named("headline").filter(|_| self.name != "headline"),
            self.parent,
        ];
        let subject = subjects
            .into_iter()
            .flatten()
            .find(|subject| !trim(subject).is_empty());
        let key = subject.map(|subject| URL_SAFE_NO_PAD.encode(Sha256::digest(subject)));
        json!([self.at.block, self.at.pointer, key]).to_string()
    }
}
