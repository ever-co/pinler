// SPDX-License-Identifier: Apache-2.0
//! The names a recording gives to values that differ in every run: ids, times and tokens.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

/// What the names of a recording stand for in this test. A name gets its value from the first answer that has it.
#[derive(Default)]
pub struct Names(BTreeMap<String, String>);

impl Names {
    pub fn give(&mut self, name: &str, value: String) {
        self.0.insert(name.to_owned(), value);
    }

    /// A recorded text with the values of this test.
    pub fn here(&self, text: &str) -> String {
        let named = self.0.iter();
        named.fold(text.to_owned(), |text, (name, value)| {
            text.replace(name, value)
        })
    }

    /// Compares an answer with the recorded one. A name seen for the first time takes the value it stands for.
    pub fn compare(&mut self, new: &Value, old: &Value, place: &str) {
        match (new, old) {
            (Value::Object(new), Value::Object(old)) => {
                assert_eq!(members(new), members(old), "{place}");
                for (name, value) in new {
                    self.compare(value, &old[name], &format!("{place}.{name}"));
                }
            }
            (Value::Array(new), Value::Array(old)) => {
                assert_eq!(new.len(), old.len(), "{place}");
                for (at, (new, old)) in new.iter().zip(old).enumerate() {
                    self.compare(new, old, &format!("{place}[{at}]"));
                }
            }
            // What two audits of the same scope share was a word of a person, and is made of their scope now.
            (Value::String(new), Value::String(old))
                if place.ends_with(".series") && !old.starts_with('<') =>
            {
                assert_eq!(new, "the shop", "{place}");
            }
            (Value::String(new), Value::String(old)) => self.named(new, old, place),
            _ => assert_eq!(new, old, "{place}"),
        }
    }

    /// Compares a text whose end may be a name, as in `pinv_<token:1>`.
    fn named(&mut self, new: &str, old: &str, place: &str) {
        let Some(start) = old.find('<') else {
            assert_eq!(new, old, "{place}");
            return;
        };
        let (before, name) = old.split_at(start);
        assert!(new.starts_with(before), "{place} is {new} and not {old}");
        let value = &new[before.len()..];
        let known = self.0.entry(name.to_owned());
        let known = known.or_insert_with(|| value.to_owned());
        assert_eq!(value, &*known, "{place} is {old}");
    }
}

fn members(object: &Map<String, Value>) -> Vec<String> {
    let mut names: Vec<_> = object.keys().cloned().collect();
    names.sort();
    names
}
