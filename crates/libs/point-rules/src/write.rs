// SPDX-License-Identifier: Apache-2.0
//! The rules as a file, in the form in which they are read.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::{About, Rule, Rules, Test, When};

impl Rules {
    /// The file of these rules. Read again, it gives the same rules.
    #[must_use]
    pub fn to_yaml(&self) -> String {
        let about = match self.about {
            About::People => "people",
            About::Companies => "companies",
        };
        let mut file = format!("score: {}\nabout: {about}\nrules:\n", self.score);
        for rule in &self.rules {
            for (place, (name, value)) in entries(rule).into_iter().enumerate() {
                let begin = if place == 0 { "  - " } else { "    " };
                // Writing into a text cannot fail.
                let _ = writeln!(file, "{begin}{name}: {value}");
            }
        }
        file
    }
}

fn entries(rule: &Rule) -> Vec<(&'static str, String)> {
    let mut entries = Vec::new();
    let mut fading = None;
    match &rule.when {
        When::Did {
            did,
            with,
            without,
            once_for,
            half_in,
        } => {
            entries.push(("did", quoted(did)));
            for (name, settings) in [("where", with), ("not_where", without)] {
                if !settings.is_empty() {
                    entries.push((name, map(settings)));
                }
            }
            let once_for = once_for.as_deref();
            entries.extend(once_for.map(|setting| ("once_for", quoted(setting))));
            fading = Some(half_in.name());
        }
        When::Fact { fact, test } => {
            entries.push(("fact", quoted(fact)));
            match test {
                Test::Between(from, to) => {
                    entries.extend(from.map(|from| ("from", from.to_string())));
                    entries.extend(to.map(|to| ("to", to.to_string())));
                }
                Test::OneOf(words) => entries.push(("one_of", list(words))),
            }
        }
        When::ActivePeople { days } => entries.push(("active_people", format!("{days} days"))),
    }
    entries.push(("points", rule.points.to_string()));
    entries.extend(rule.at_most.map(|most| ("at_most", most.to_string())));
    entries.extend(fading.map(|time| ("half_in", time.to_owned())));
    entries
}

fn map(settings: &BTreeMap<String, Vec<String>>) -> String {
    let pairs = settings
        .iter()
        .map(|(name, values)| format!("{}: {}", quoted(name), list(values)));
    format!("{{ {} }}", pairs.collect::<Vec<_>>().join(", "))
}

fn list(values: &[String]) -> String {
    let values: Vec<String> = values.iter().map(|value| quoted(value)).collect();
    format!("[{}]", values.join(", "))
}

/// Words that a reader of YAML takes for something else than a text.
const NO_TEXTS: [&str; 9] = ["true", "false", "null", "yes", "no", "on", "off", "y", "n"];

/// A plain word as it is, everything else between quotes.
fn quoted(text: &str) -> String {
    let begins = text.starts_with(|sign: char| sign.is_ascii_lowercase());
    let is_sign =
        |sign: char| sign.is_ascii_lowercase() || sign.is_ascii_digit() || "-.".contains(sign);
    if begins && text.chars().all(is_sign) && !NO_TEXTS.contains(&text) {
        return text.to_owned();
    }
    let mut written = String::from("\"");
    for sign in text.chars() {
        match sign {
            '"' | '\\' => written.extend(['\\', sign]),
            sign if sign.is_control() || matches!(sign, '\u{feff}' | '\u{2028}' | '\u{2029}') => {
                let _ = write!(written, "\\u{:04X}", u32::from(sign));
            }
            sign => written.push(sign),
        }
    }
    written.push('"');
    written
}
