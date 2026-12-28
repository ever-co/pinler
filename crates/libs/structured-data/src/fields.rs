// SPDX-License-Identifier: Apache-2.0
//! Reads the fields of a form, which may hold anything.

use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::loose;
use serde_json::Value;

/// The text of a field without the spaces around it. A missing field has none.
pub(crate) fn text(fields: &Value, name: &str) -> String {
    clean(&fields[name])
}

/// The text of a value without the spaces around it.
pub(crate) fn clean(value: &Value) -> String {
    trim(&loose::text(value)).to_owned()
}

/// One row of a form with its place in the list.
#[derive(Clone, Copy)]
pub(crate) struct Row<'a> {
    pub(crate) value: &'a Value,
    pub(crate) index: usize,
}

impl Row<'_> {
    /// The number a person counts it as.
    pub(crate) fn number(self) -> usize {
        self.index + 1
    }
}

/// The rows of a list that say something. A row left blank, such as a new one in a form, is skipped, and the others
/// keep their place.
pub(crate) fn rows(list: &Value) -> impl Iterator<Item = Row<'_>> {
    let list = list.as_array().map_or_default(Vec::as_slice);
    let rows = list.iter().enumerate();
    let rows = rows.map(|(index, value)| Row { value, index });
    rows.filter(|row| says_something(row.value))
}

fn says_something(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(is_true) => *is_true,
        Value::Number(_) => true,
        Value::String(text) => !trim(text).is_empty(),
        Value::Array(items) => items.iter().any(says_something),
        Value::Object(members) => members.values().any(says_something),
    }
}
