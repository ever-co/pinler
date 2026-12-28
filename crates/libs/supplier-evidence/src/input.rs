// SPDX-License-Identifier: Apache-2.0
//! The check of what a person filled in, before a run is paid for. Every field that is wrong gets its own sentence,
//! named by its label.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::length::characters;
use serde_json::{Map, Value};
use time::Date;
use time::format_description::BorrowedFormatItem;
use time::macros::format_description;

use crate::country::is_country;

const DAY: &[BorrowedFormatItem<'static>] = format_description!("[year]-[month]-[day]");
/// How long `2026-01-31` is.
const DAY_LENGTH: usize = 10;

/// Whether a field was left empty. A plan lets an empty required field pass, because the client of the contract refuses
/// it with a sentence of its own, the same one for every supplier.
#[must_use]
pub fn is_blank(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::String(text)) => trim(text).is_empty(),
        Some(_) => false,
    }
}

/// Checks the fields of one input and collects what is wrong with them.
#[derive(Debug)]
pub struct InputCheck<'a> {
    input: &'a Map<String, Value>,
    sentences: Vec<String>,
}

impl<'a> InputCheck<'a> {
    /// The check of this input.
    #[must_use]
    pub const fn new(input: &'a Map<String, Value>) -> Self {
        Self {
            input,
            sentences: Vec::new(),
        }
    }

    /// A field as it came.
    #[must_use]
    pub fn value(&self, name: &str) -> Option<&'a Value> {
        self.input.get(name)
    }

    /// A text of 1 to `longest` characters, without the spaces around it. It is empty when it was refused.
    pub fn text(&mut self, name: &str, label: &str, longest: usize) -> &'a str {
        let Some(text) = self.value(name).and_then(Value::as_str) else {
            self.refuse(format!("{label}: enter a text."));
            return "";
        };
        let text = trim(text);
        if text.is_empty() {
            self.refuse(format!("{label}: enter a value."));
        } else if characters(text) > longest {
            self.refuse(format!("{label}: use at most {longest} characters."));
        } else {
            return text;
        }
        ""
    }

    /// One of these choices. It is the first one when it was refused.
    pub fn choice(&mut self, name: &str, label: &str, choices: &[&'static str]) -> &'static str {
        let chosen = self.value(name).and_then(Value::as_str);
        let found = choices.iter().find(|choice| Some(**choice) == chosen);
        found
            .or_else(|| {
                self.refuse(format!("{label}: choose one of {}.", choices.join(", ")));
                choices.first()
            })
            .copied()
            .unwrap_or_default()
    }

    /// One of these choices, and the first one when the field was left empty.
    pub fn choice_or_first(
        &mut self,
        name: &str,
        label: &str,
        choices: &[&'static str],
    ) -> &'static str {
        if is_blank(self.value(name)) {
            return choices.first().copied().unwrap_or_default();
        }
        self.choice(name, label, choices)
    }

    /// The code of a country in small letters, or nothing when the field was left empty.
    pub fn country(&mut self, name: &str, label: &str) -> Option<String> {
        let value = self.value(name);
        if is_blank(value) {
            return None;
        }
        let country = value.and_then(Value::as_str).map(trim);
        let country = country.filter(|country| is_country(country));
        if country.is_none() {
            self.refuse(format!("{label}: enter a two-letter country code."));
        }
        country.map(str::to_ascii_lowercase)
    }

    /// A day written as `2026-01-31`, or nothing when the field was left empty or refused.
    pub fn day(&mut self, name: &str, label: &str) -> Option<Date> {
        let Some(written) = self.value(name)?.as_str() else {
            self.refuse(format!("{label}: enter a text."));
            return None;
        };
        if written.is_empty() {
            return None;
        }
        let day = day_of(written);
        if day.is_none() {
            self.refuse(format!("{label}: enter a date as YYYY-MM-DD."));
        }
        day
    }

    /// Adds a sentence about a field.
    pub fn refuse(&mut self, sentence: impl Into<String>) {
        self.sentences.push(sentence.into());
    }

    /// Ends the check.
    ///
    /// # Errors
    ///
    /// When a field was refused, with the sentences for the person who filled it in.
    pub fn end(self) -> Answer<()> {
        if self.sentences.is_empty() {
            return Ok(());
        }
        let sentence = self.sentences.join(" ");
        Err(CallError::permanent("invalid_input", sentence.clone()).person(sentence))
    }
}

fn day_of(written: &str) -> Option<Date> {
    let is_plain =
        written.len() == DAY_LENGTH && written.starts_with(|sign: char| sign.is_ascii_digit());
    is_plain.then(|| Date::parse(written, DAY).ok()).flatten()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const ENGINES: &[&str] = &["first", "second"];

    fn refusal(input: &Value) -> Option<String> {
        let mut check = InputCheck::new(input.as_object().expect("an object"));
        check.choice("engine", "Answer surface", ENGINES);
        check.text("prompt", "Buyer question", 5);
        check.end().err().and_then(|error| error.person)
    }

    #[test]
    fn what_fits_is_read() {
        let input = json!({ "engine": "second", "prompt": "  a b  " });
        let mut check = InputCheck::new(input.as_object().expect("an object"));
        assert_eq!(check.choice("engine", "Answer surface", ENGINES), "second");
        assert_eq!(check.text("prompt", "Buyer question", 5), "a b");
        assert!(check.end().is_ok());
    }

    #[test]
    fn every_wrong_field_gets_its_sentence() {
        let cases = [
            (
                json!({ "engine": "first" }),
                "Buyer question: enter a text.",
            ),
            (
                json!({ "engine": "first", "prompt": 7 }),
                "Buyer question: enter a text.",
            ),
            (
                json!({ "engine": "first", "prompt": " " }),
                "Buyer question: enter a value.",
            ),
            (
                json!({ "engine": "first", "prompt": "abcdef" }),
                "Buyer question: use at most 5 characters.",
            ),
            (
                json!({ "prompt": "abc" }),
                "Answer surface: choose one of first, second.",
            ),
            (
                json!({ "engine": 7, "prompt": "" }),
                "Answer surface: choose one of first, second. Buyer question: enter a value.",
            ),
        ];
        for (input, sentence) in cases {
            assert_eq!(refusal(&input).as_deref(), Some(sentence));
        }
    }

    #[test]
    fn an_empty_field_has_its_first_choice_and_no_country() {
        for empty in [
            json!({}),
            json!({ "engine": "", "country": " " }),
            json!({ "engine": null, "country": null }),
        ] {
            let mut check = InputCheck::new(empty.as_object().expect("an object"));
            assert_eq!(
                check.choice_or_first("engine", "Answer surface", ENGINES),
                "first"
            );
            assert_eq!(check.country("country", "Country"), None);
            assert!(check.end().is_ok());
        }
        let chosen = json!({ "engine": "second", "country": " GB " });
        let mut check = InputCheck::new(chosen.as_object().expect("an object"));
        assert_eq!(
            check.choice_or_first("engine", "Answer surface", ENGINES),
            "second"
        );
        assert_eq!(check.country("country", "Country").as_deref(), Some("gb"));
        assert!(check.end().is_ok());
        let wrong = json!({ "engine": "third", "country": "Spain" });
        let mut check = InputCheck::new(wrong.as_object().expect("an object"));
        check.choice_or_first("engine", "Answer surface", ENGINES);
        check.country("country", "Country");
        let refused = check.end().expect_err("a refusal");
        let both = "Answer surface: choose one of first, second. Country: enter a two-letter country code.";
        assert_eq!(refused.person.as_deref(), Some(both));
    }

    #[test]
    fn a_day_has_one_form() {
        for (written, day) in [
            (json!("2025-08-01"), Some("2025-08-01")),
            (json!("2028-02-29"), Some("2028-02-29")),
            (json!("2025-02-29"), None),
            (json!("2025-8-1"), None),
            (json!("+025-08-01"), None),
            (json!("20250801"), None),
            (json!("2025-08-01T00:00:00Z"), None),
            (json!(" 2025-08-01"), None),
            (json!("2025-08-0\u{661}"), None),
            (json!(20_250_801), None),
        ] {
            let input = Map::from_iter([("from".to_owned(), written.clone())]);
            let mut check = InputCheck::new(&input);
            let read = check.day("from", "Start date").map(|day| day.to_string());
            assert_eq!(read.as_deref(), day, "{written}");
            assert_eq!(check.end().is_ok(), day.is_some(), "{written}");
        }
        for empty in [json!({}), json!({ "from": "" })] {
            let mut check = InputCheck::new(empty.as_object().expect("an object"));
            assert_eq!(check.day("from", "Start date"), None);
            assert!(check.end().is_ok(), "{empty}");
        }
    }

    #[test]
    fn an_emoji_is_one_character() {
        let input = json!({ "engine": "first", "prompt": "\u{1f600}".repeat(5) });
        assert_eq!(refusal(&input), None);
    }
}
