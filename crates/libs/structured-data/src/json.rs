// SPDX-License-Identifier: Apache-2.0
//! JSON whose members keep the order they were put in.

use ever_pinler_stable_json::{number, number_text};
use ever_pinler_text_rules::characters::trim;
use serde::ser::{Serialize, Serializer};
use serde_json::Value;

const INDENT: &str = "  ";

/// A value of structured data.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonLd {
    /// A text.
    Text(String),
    /// A whole number of something.
    Count(f64),
    /// Several values.
    List(Vec<JsonLd>),
    /// Members in their order.
    Object(Vec<(&'static str, JsonLd)>),
}

impl Serialize for JsonLd {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Text(text) => serializer.serialize_str(text),
            Self::Count(count) => number(*count).serialize(serializer),
            Self::List(items) => serializer.collect_seq(items),
            Self::Object(members) => {
                serializer.collect_map(members.iter().map(|(name, value)| (name, value)))
            }
        }
    }
}

impl JsonLd {
    pub(crate) fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    /// An object that says what it is.
    pub(crate) fn typed(kind: impl Into<String>) -> Self {
        Self::Object(vec![("@type", Self::text(kind))])
    }

    /// The object a page carries, before its own members.
    pub(crate) fn page(kind: impl Into<String>) -> Self {
        let context = ("@context", Self::text("https://schema.org"));
        Self::Object(vec![context, ("@type", Self::text(kind))])
    }

    /// Adds a member. One that says nothing is left out: none, a blank text, an empty list.
    pub(crate) fn with(mut self, name: &'static str, value: impl Into<Option<Self>>) -> Self {
        let value = value.into().filter(|value| !value.is_empty());
        if let (Self::Object(members), Some(value)) = (&mut self, value) {
            members.push((name, value));
        }
        self
    }

    fn is_empty(&self) -> bool {
        match self {
            Self::Text(text) => trim(text).is_empty(),
            Self::List(items) => items.is_empty(),
            Self::Count(_) | Self::Object(_) => false,
        }
    }

    /// One value stands alone, several stand in a list.
    pub(crate) fn one_or_list(mut values: Vec<Self>) -> Self {
        if values.len() == 1 {
            return values.remove(0);
        }
        Self::List(values)
    }

    /// The text to paste into a page.
    pub(crate) fn to_text(&self) -> String {
        let mut text = String::new();
        self.write(&mut text, 0);
        text
    }

    fn write(&self, text: &mut String, level: usize) {
        match self {
            Self::Text(value) => text.push_str(&quoted(value)),
            Self::Count(count) => text.push_str(&number_text(*count)),
            Self::List(items) => {
                write_block(text, level, ['[', ']'], items, |text, item| {
                    item.write(text, level + 1);
                });
            }
            Self::Object(members) => {
                write_block(text, level, ['{', '}'], members, |text, (name, value)| {
                    text.push_str(&quoted(name));
                    text.push_str(": ");
                    value.write(text, level + 1);
                });
            }
        }
    }
}

fn quoted(text: &str) -> String {
    Value::from(text).to_string()
}

fn write_block<T>(
    text: &mut String,
    level: usize,
    [open, close]: [char; 2],
    entries: &[T],
    write_entry: impl Fn(&mut String, &T),
) {
    text.push(open);
    let mut separator = "\n";
    for entry in entries {
        text.push_str(separator);
        text.push_str(&INDENT.repeat(level + 1));
        write_entry(text, entry);
        separator = ",\n";
    }
    if !entries.is_empty() {
        text.push('\n');
        text.push_str(&INDENT.repeat(level));
    }
    text.push(close);
}
