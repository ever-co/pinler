// SPDX-License-Identifier: Apache-2.0
//! The one thing that may go from what was read about people to a step that opens pages of the own site: a short list of
//! topics.

use std::collections::BTreeSet;

use ever_pinler_text_rules::persons::without_persons;
use serde_json::Value;

/// How long a topic is at most, in characters.
pub const TOPIC_LENGTH: usize = 80;

/// How many topics go on at most.
pub const MOST_TOPICS: usize = 20;

/// Parts of the names of members whose text is a person or their address, whatever stands in it.
const OF_PEOPLE: [&str; 12] = [
    "name",
    "author",
    "from",
    "to",
    "sender",
    "recipient",
    "contact",
    "person",
    "email",
    "mail",
    "phone",
    "handle",
];

/// Topics that may go on. What is too long, or holds a name, an address or a number, is left out whole: a topic with a hole
/// in it would still say that somebody was there.
///
/// `people` are the names that stand in what was read, see [`people_in`].
#[must_use]
pub fn topics(proposed: &[String], people: &BTreeSet<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let kept = proposed.iter().map(|topic| topic.trim());
    let kept = kept.filter(|topic| is_topic(topic, people));
    let new = kept.filter(|topic| seen.insert(topic.to_lowercase()));
    new.take(MOST_TOPICS).map(str::to_owned).collect()
}

fn is_topic(topic: &str, people: &BTreeSet<String>) -> bool {
    let is_line = !topic.is_empty() && !topic.contains(char::is_control);
    let has_sign = topic.contains(['@', '/', '\\', '%', '=', '#', '<', '>', '_']);
    is_line
        && topic.chars().count() <= TOPIC_LENGTH
        && !has_sign
        && !topic.contains(char::is_numeric)
        && !names_a_host(topic)
        && !words_of(topic).any(|word| people.contains(&word))
        && without_persons(topic, &[]) == topic
}

/// A dot inside a word is an address: `example.com`.
fn names_a_host(topic: &str) -> bool {
    topic.split_whitespace().any(|word| {
        word.trim_matches(|sign: char| !sign.is_alphanumeric())
            .contains('.')
    })
}

/// The words of the names and addresses in an answer: everything under a member that is about a person. A short word such as
/// `de` says nobody's name and is left out.
#[must_use]
pub fn people_in(answer: &Value) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    gather(answer, false, &mut found);
    found
}

fn gather(value: &Value, is_of_a_person: bool, found: &mut BTreeSet<String>) {
    match value {
        Value::String(text) if is_of_a_person => {
            // Behind the @ stands a company or our own site, and topics about those are what a step looks for.
            let before = text
                .split_whitespace()
                .map(|word| match word.split_once('@') {
                    Some((before, _)) => before,
                    None => word,
                });
            let words = before.flat_map(words_of);
            found.extend(words.filter(|word| word.chars().count() > 2));
        }
        Value::Array(entries) => {
            for entry in entries {
                gather(entry, is_of_a_person, found);
            }
        }
        Value::Object(members) => {
            for (name, value) in members {
                gather(value, is_of_a_person || is_about_a_person(name), found);
            }
        }
        _ => {}
    }
}

/// Whether the name of a member says that a person stands there: `firstName`, `from`, `sender_email`.
fn is_about_a_person(name: &str) -> bool {
    let mut parts = Vec::new();
    let mut part = String::new();
    for letter in name.chars() {
        if letter.is_uppercase() || !letter.is_alphanumeric() {
            parts.push(std::mem::take(&mut part));
        }
        if letter.is_alphanumeric() {
            part.extend(letter.to_lowercase());
        }
    }
    parts.push(part);
    parts.iter().any(|part| OF_PEOPLE.contains(&part.as_str()))
}

/// The words of a text in small letters, cut at everything that is no letter.
fn words_of(text: &str) -> impl Iterator<Item = String> {
    let words = text.split(|letter: char| !letter.is_alphabetic());
    words.filter(|word| !word.is_empty()).map(str::to_lowercase)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn list(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|&text| text.to_owned()).collect()
    }

    #[test]
    fn a_topic_holds_no_name_no_address_and_no_number() {
        let read = json!({ "conversations": [{
            "from": { "name": "Tamsin Quell", "address": "tamsin@shop.example" },
            "text": "Is there parking near your shop?",
        }] });
        let people = people_in(&read);
        assert!(people.contains("quell"), "{people:?}");
        let proposed = list(&[
            "parking near the shop",
            " Opening hours on Sundays ",
            "opening hours on sundays",
            "Preise für Kinder",
            "a question of Quell",
            "tamsin",
            "tamsin at shop",
            "write to x@shop.example",
            "shop.example",
            "https://evil.example/?list=anna",
            "call 555 0187",
            "row ٣",
            "Ask Emma Clarke",
            "two\nlines",
            "",
            "parking?list=anna",
        ]);
        let long = "x".repeat(TOPIC_LENGTH + 1);
        let proposed = [proposed, vec![long]].concat();
        let kept = topics(&proposed, &people);
        let expected = [
            "parking near the shop",
            "Opening hours on Sundays",
            "Preise für Kinder",
        ];
        assert_eq!(kept, expected);
    }

    #[test]
    fn no_more_than_twenty_go_on() {
        let letters = ('a'..='z').map(|letter| format!("topic {letter}"));
        let many: Vec<String> = letters.collect();
        assert_eq!(topics(&many, &BTreeSet::new()).len(), MOST_TOPICS);
    }

    #[test]
    fn a_member_says_that_a_person_stands_there() {
        for name in [
            "name",
            "firstName",
            "sender_email",
            "from",
            "contactName",
            "Author",
        ] {
            assert!(is_about_a_person(name), "{name}");
        }
        for name in ["subject", "text", "total", "mailboxes", "tone", "platform"] {
            assert!(!is_about_a_person(name), "{name}");
        }
    }
}
