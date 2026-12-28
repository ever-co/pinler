// SPDX-License-Identifier: Apache-2.0
//! The values of a call as a person reads them before their yes: every one, whole, under its name.

use serde_json::Value;
use uuid::Uuid;

/// A value that takes something away reads as this, so nobody overlooks it.
const EMPTY: &str = "(empty)";

/// `intervalMinutes` reads as "Interval minutes".
pub(super) fn label(name: &str) -> String {
    let mut words = String::new();
    for letter in name.chars() {
        match letter {
            '_' | '-' => words.push(' '),
            letter if letter.is_uppercase() && !words.is_empty() => {
                words.push(' ');
                words.extend(letter.to_lowercase());
            }
            letter if words.is_empty() => words.extend(letter.to_uppercase()),
            letter => words.push(letter),
        }
    }
    words
}

/// The value line by line: a list gives one for each entry, an object one for each member.
pub(super) fn whole(value: &Value) -> Vec<String> {
    match value {
        Value::Array(entries) if !entries.is_empty() => entries.iter().map(line).collect(),
        Value::Object(members) if !members.is_empty() => {
            let members = members.iter();
            members
                .map(|(name, value)| format!("{}: {}", label(name), line(value)))
                .collect()
        }
        _ => vec![line(value)],
    }
}

/// Whether the value is an id of Pinler, or holds one.
pub(super) fn holds_an_id(value: &Value) -> bool {
    match value {
        Value::String(text) => Uuid::parse_str(text.trim()).is_ok(),
        Value::Array(entries) => entries.iter().any(holds_an_id),
        Value::Object(members) => members.values().any(holds_an_id),
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

fn line(value: &Value) -> String {
    match value {
        Value::Null => EMPTY.to_owned(),
        Value::String(text) if text.trim().is_empty() => EMPTY.to_owned(),
        Value::String(text) => text.clone(),
        Value::Bool(answer) => if *answer { "yes" } else { "no" }.to_owned(),
        Value::Number(number) => number.to_string(),
        Value::Array(entries) if entries.is_empty() => EMPTY.to_owned(),
        Value::Array(entries) => entries.iter().map(line).collect::<Vec<_>>().join(", "),
        Value::Object(members) => {
            let members = members.iter();
            let members = members.map(|(name, value)| format!("{}: {}", label(name), line(value)));
            members.collect::<Vec<_>>().join("; ")
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_name_reads_as_words() {
        for (name, words) in [
            ("intervalMinutes", "Interval minutes"),
            ("website_url", "Website url"),
            ("name", "Name"),
            ("", ""),
        ] {
            assert_eq!(label(name), words);
        }
    }

    #[test]
    fn every_value_is_there_whole_and_nothing_reads_as_empty_unseen() {
        let long = "a".repeat(9_000);
        for (value, lines) in [
            (json!(long), vec![long.as_str()]),
            (json!(null), vec![EMPTY]),
            (json!(""), vec![EMPTY]),
            (json!([]), vec![EMPTY]),
            (json!(["a", true, 3, null]), vec!["a", "yes", "3", EMPTY]),
            (
                json!([{ "ownedBy": ["us", "them"] }]),
                vec!["Owned by: us, them"],
            ),
            (
                json!({ "days": { "monday": false } }),
                vec!["Days: Monday: no"],
            ),
        ] {
            assert_eq!(whole(&value), lines, "{value}");
        }
    }

    #[test]
    fn an_id_is_found_however_deep() {
        let id = "0190f0a0-0000-7000-8000-000000000003";
        for value in [json!(id), json!([id]), json!({ "a": [{ "b": id }] })] {
            assert!(holds_an_id(&value), "{value}");
        }
        for value in [
            json!("keyword-service"),
            json!(72),
            json!(format!("See {id}")),
        ] {
            assert!(!holds_an_id(&value), "{value}");
        }
    }
}
