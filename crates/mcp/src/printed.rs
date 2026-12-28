// SPDX-License-Identifier: Apache-2.0
//! The text of an answer as the old server printed it: the members of an object in the order the API wrote them, names
//! that are whole numbers first, every number as a 64-bit float, no spaces.

use std::fmt;

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Number, Value};

/// The largest name the old language keeps in the order of numbers.
const LAST_INDEX: u64 = u32::MAX as u64 - 1;

/// A JSON value that keeps the order of its members.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Ordered {
    Plain(Value),
    List(Vec<Self>),
    Members(Vec<(String, Self)>),
}

/// The text of a JSON answer, or nothing when it is no JSON.
pub(crate) fn printed(bytes: &[u8]) -> Option<String> {
    let value: Ordered = serde_json::from_slice(bytes).ok()?;
    let mut text = String::new();
    write(&mut text, &value);
    Some(text)
}

fn write(text: &mut String, value: &Ordered) {
    match value {
        Ordered::Plain(Value::Number(number)) => text.push_str(&as_float(number)),
        Ordered::Plain(plain) => text.push_str(&plain.to_string()),
        Ordered::List(entries) => {
            text.push('[');
            for (place, entry) in entries.iter().enumerate() {
                if place > 0 {
                    text.push(',');
                }
                write(text, entry);
            }
            text.push(']');
        }
        Ordered::Members(members) => write_members(text, members),
    }
}

fn write_members(text: &mut String, members: &[(String, Ordered)]) {
    text.push('{');
    for (place, (name, value)) in in_the_old_order(members).into_iter().enumerate() {
        if place > 0 {
            text.push(',');
        }
        text.push_str(&Value::String(name.clone()).to_string());
        text.push(':');
        write(text, value);
    }
    text.push('}');
}

/// A name given twice keeps its first place and its last value; names that are whole numbers go first, the smallest
/// first.
fn in_the_old_order(members: &[(String, Ordered)]) -> Vec<&(String, Ordered)> {
    let mut kept: Vec<&(String, Ordered)> = Vec::new();
    for member in members {
        match kept.iter_mut().find(|other| other.0 == member.0) {
            Some(other) => *other = member,
            None => kept.push(member),
        }
    }
    let (mut numbered, named): (Vec<_>, Vec<_>) = kept
        .into_iter()
        .partition(|(name, _)| index(name).is_some());
    numbered.sort_by_key(|(name, _)| index(name));
    numbered.extend(named);
    numbered
}

fn index(name: &str) -> Option<u64> {
    let canonical = name == "0" || !name.starts_with('0');
    let number: u64 = name.parse().ok().filter(|_| canonical)?;
    (number <= LAST_INDEX && name.bytes().all(|byte| byte.is_ascii_digit())).then_some(number)
}

/// A number as the old language holds it: a 64-bit float, written in its shortest form.
fn as_float(number: &Number) -> String {
    let float = number.as_f64().unwrap_or_default();
    let float = if float == 0.0 { 0.0 } else { float };
    let value = Number::from_f64(float).map_or(Value::Null, Value::Number);
    ever_pinler_stable_json::canonical(&value)
}

impl<'de> Deserialize<'de> for Ordered {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(OrderedVisitor)
    }
}

struct OrderedVisitor;

impl<'de> Visitor<'de> for OrderedVisitor {
    type Value = Ordered;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Ordered, E> {
        Ok(Ordered::Plain(Value::Null))
    }

    fn visit_bool<E>(self, value: bool) -> Result<Ordered, E> {
        Ok(Ordered::Plain(value.into()))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Ordered, E> {
        Ok(Ordered::Plain(value.into()))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Ordered, E> {
        Ok(Ordered::Plain(value.into()))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Ordered, E> {
        let number = Number::from_f64(value).map_or(Value::Null, Value::Number);
        Ok(Ordered::Plain(number))
    }

    fn visit_str<E>(self, value: &str) -> Result<Ordered, E> {
        Ok(Ordered::Plain(value.into()))
    }

    fn visit_string<E>(self, value: String) -> Result<Ordered, E> {
        Ok(Ordered::Plain(value.into()))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut entries: A) -> Result<Ordered, A::Error> {
        let mut list = Vec::new();
        while let Some(entry) = entries.next_element()? {
            list.push(entry);
        }
        Ok(Ordered::List(list))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<Ordered, A::Error> {
        let mut kept = Vec::new();
        while let Some(member) = members.next_entry::<String, Ordered>()? {
            kept.push(member);
        }
        Ok(Ordered::Members(kept))
    }
}

#[cfg(test)]
mod tests {
    use super::printed;

    #[test]
    fn an_answer_keeps_the_order_of_its_members_with_whole_numbers_first() {
        let sent = br#"{"b":1,"10":2,"a":3,"9":4,"b":5,"007":6}"#;
        let expected = r#"{"9":4,"10":2,"b":5,"a":3,"007":6}"#;
        assert_eq!(printed(sent).as_deref(), Some(expected));
    }

    #[test]
    fn a_number_is_written_as_the_old_language_holds_it() {
        let sent =
            br#"{"whole":1.0,"exponent":1e21,"tiny":1e-7,"large":9007199254740993,"minus":-0.0}"#;
        let expected =
            r#"{"whole":1,"exponent":1e+21,"tiny":1e-7,"large":9007199254740992,"minus":0}"#;
        assert_eq!(printed(sent).as_deref(), Some(expected));
    }

    #[test]
    fn a_text_that_is_no_json_has_no_print() {
        assert_eq!(printed(b"ready"), None);
        assert_eq!(printed(b""), None);
    }
}
