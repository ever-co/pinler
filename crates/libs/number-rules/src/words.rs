// SPDX-License-Identifier: Apache-2.0
//! The sentence that says how we know.

use schemars::JsonSchema;
use serde::Deserialize;

use crate::{Against, Finding};

/// The sentences of one language. A name in braces is the place of a number.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Words {
    /// The sign between thousands.
    pub thousands: String,
    /// The sign before a part of one.
    pub decimal: String,
    /// The usual figures lie between two: `{least}`, `{most}`, `{days}`, `{day}`, `{value}`.
    pub usual: String,
    /// The usual figures are all the same: `{least}`, `{days}`, `{day}`, `{value}`.
    pub usual_one: String,
    /// Nothing happened for days: `{days}`, `{day}`, `{value}`.
    pub quiet: String,
    /// The mean of a short time and of a long one: `{short}`, `{short_days}`, `{long}`, `{long_days}`.
    pub rises: String,
    /// A line and the figure before: `{before}`, `{day}`, `{value}`, `{line}`.
    pub line: String,
}

impl Words {
    /// A number as a person writes it, with one place after the point below 100 where it is not whole.
    fn number(&self, number: f64) -> String {
        let rounded = (number * 10.0).round() / 10.0;
        let is_whole = rounded.abs() >= 100.0 || rounded.fract().abs() < 0.05;
        let places = usize::from(!is_whole);
        let text = format!("{:.places$}", rounded.abs());
        let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
        let mut written = String::new();
        if rounded < 0.0 {
            written.push('-');
        }
        for (place, digit) in whole.chars().enumerate() {
            if place > 0 && (whole.len() - place).is_multiple_of(3) {
                written.push_str(&self.thousands);
            }
            written.push(digit);
        }
        if !part.is_empty() {
            written.push_str(&self.decimal);
            written.push_str(part);
        }
        written
    }
}

impl Finding {
    /// Why we say so: what is usual, and the figure of the day. `day` is what the day is called, such as `Yesterday`.
    #[must_use]
    pub fn how_we_know(&self, words: &Words, day: &str) -> String {
        let number = |number: f64| words.number(number);
        let (sentence, mut places) = match self.against {
            Against::Usual(usual) => {
                let least = number(usual.least);
                let most = number(usual.most);
                let sentence = if least == most {
                    &words.usual_one
                } else {
                    &words.usual
                };
                let days = usual.days.to_string();
                (
                    sentence,
                    vec![("least", least), ("most", most), ("days", days)],
                )
            }
            Against::Quiet(days) => (&words.quiet, vec![("days", days.to_string())]),
            Against::Means { short, long } => {
                let places = vec![
                    ("short", number(short.0)),
                    ("short_days", short.1.to_string()),
                    ("long", number(long.0)),
                    ("long_days", long.1.to_string()),
                ];
                (&words.rises, places)
            }
            Against::Line { line, before } => {
                let places = vec![("line", number(line)), ("before", number(before))];
                (&words.line, places)
            }
        };
        places.push(("value", number(self.value)));
        places.push(("day", day.to_owned()));
        let mut written = sentence.clone();
        for (name, value) in places {
            written = written.replace(&format!("{{{name}}}"), &value);
        }
        written
    }
}
