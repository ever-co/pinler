// SPDX-License-Identifier: Apache-2.0
//! What came in, before anybody looked at it.

use std::collections::BTreeMap;

use serde_json::Value as Json;

use crate::amount::Amount;

/// The values of one answer by the name of their field, from form data or from JSON. Both ways lead to the same decision.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sent {
    given: BTreeMap<String, Given>,
}

/// What stands under one name.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Given {
    /// Texts. A form sends a name once for each choice that is taken.
    Texts(Vec<String>),
    /// A number of a JSON document. It is written in one way in every language.
    Number(f64),
    /// Something no field takes, such as an object.
    Odd,
}

impl Sent {
    /// The pairs of form data in their order. A name that comes again adds a value.
    pub fn form<N, V>(pairs: impl IntoIterator<Item = (N, V)>) -> Self
    where
        N: Into<String>,
        V: Into<String>,
    {
        let mut given: BTreeMap<String, Given> = BTreeMap::new();
        for (name, value) in pairs {
            let texts = given.entry(name.into());
            let texts = texts.or_insert_with(|| Given::Texts(Vec::new()));
            if let Given::Texts(texts) = texts {
                texts.push(value.into());
            }
        }
        Self { given }
    }

    /// The members of a JSON object. A list is one name with several values, `true` is a tick, `null` is nothing.
    #[must_use]
    pub fn json(members: &serde_json::Map<String, Json>) -> Self {
        let read = |(name, value): (&String, &Json)| (name.clone(), Given::of(value));
        Self {
            given: members.iter().map(read).collect(),
        }
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Given> {
        self.given.get(name)
    }

    /// The names that came, in the order of the alphabet.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.given.keys().map(String::as_str)
    }

    /// The first text under a name, as it came. A page that comes back shows it again.
    #[must_use]
    pub fn typed(&self, name: &str) -> Option<&str> {
        match self.given.get(name)? {
            Given::Texts(texts) => texts.first().map(String::as_str),
            Given::Number(_) | Given::Odd => None,
        }
    }

    /// Whether a tick came set.
    #[must_use]
    pub fn is_ticked(&self, name: &str) -> bool {
        self.typed(name).and_then(tick) == Some(true)
    }

    /// Whether this value came under a name, for a choice or a tick on a page that comes back.
    #[must_use]
    pub fn has(&self, name: &str, value: &str) -> bool {
        match self.given.get(name) {
            Some(Given::Texts(texts)) => texts.iter().any(|one| one == value),
            _ => false,
        }
    }
}

/// What a text says about a tick. Nothing for a text that says neither.
pub(crate) fn tick(text: &str) -> Option<bool> {
    match text.trim() {
        "yes" | "on" | "true" | "1" => Some(true),
        "" | "no" | "off" | "false" | "0" => Some(false),
        _ => None,
    }
}

impl Given {
    fn of(value: &Json) -> Self {
        let text = |one: &Json| match one {
            Json::String(text) => Some(text.clone()),
            Json::Number(number) => Some(number.to_string()),
            _ => None,
        };
        match value {
            Json::Null => Self::Texts(Vec::new()),
            Json::Bool(true) => Self::Texts(vec!["yes".to_owned()]),
            Json::Bool(false) => Self::Texts(vec!["no".to_owned()]),
            Json::String(text) => Self::Texts(vec![text.clone()]),
            Json::Number(number) => number.as_f64().map_or(Self::Odd, Self::Number),
            Json::Array(list) => {
                let texts: Option<Vec<String>> = list.iter().map(text).collect();
                texts.map_or(Self::Odd, Self::Texts)
            }
            Json::Object(_) => Self::Odd,
        }
    }

    /// The one text, or nothing when there is none or when it is something else. Of several the first counts.
    pub(crate) fn text(&self) -> Option<String> {
        match self {
            Self::Texts(texts) => Some(texts.first().cloned().unwrap_or_default()),
            Self::Number(number) => {
                let amount = Amount::read_number(*number);
                Some(amount.map_or_else(|| number.to_string(), |amount| amount.to_string()))
            }
            Self::Odd => None,
        }
    }
}
