// SPDX-License-Identifier: Apache-2.0
//! The sentence of each line.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Deserialize;

use crate::{Line, Rule, When};

/// The sentences of one language. A name in braces is a place that is filled in.
///
/// Of several sentences the first counts whose places all have a value, so the richest stands first and one without a
/// place last.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Words {
    /// For each declaration what somebody did, such as "Filled in *{form}*". The places are its settings.
    pub did: BTreeMap<String, Vec<String>>,
    /// For each fact what it says. The place has the name of the fact.
    pub facts: BTreeMap<String, Vec<String>>,
    /// People of a company who were active.
    pub active_people: People,
    /// `{what}` happened twice.
    pub twice: String,
    /// `{what}` happened `{times}` times.
    pub times: String,
    /// `{what}` with its `{day}` and `{month}`.
    pub dated: String,
    /// The names of the months, from January on.
    #[schemars(length(min = 12, max = 12))]
    pub months: Vec<String>,
}

/// How many people were active.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct People {
    /// One of them.
    pub one: String,
    /// `{times}` of them.
    pub many: String,
}

impl Words {
    /// What a line of this rule says, such as "Followed *Prices*, twice, 24 February". `name` gives the words for the
    /// value of a setting. Nothing when nobody wrote a sentence for it.
    #[must_use]
    pub fn sentence(
        &self,
        line: &Line,
        rule: &Rule,
        name: impl Fn(&str, &str) -> String,
    ) -> Option<String> {
        let times = line.times.to_string();
        let what = match &rule.when {
            When::Did { did, .. } => richest(self.did.get(did)?, line, name)?,
            When::Fact { fact, .. } => richest(self.facts.get(fact)?, line, name)?,
            When::ActivePeople { .. } if line.times == 1 => {
                return Some(self.active_people.one.clone());
            }
            When::ActivePeople { .. } => {
                return Some(self.active_people.many.replace("{times}", &times));
            }
        };
        let what = match line.times {
            0 | 1 => what,
            2 => self.twice.replace("{what}", &what),
            _ => filled(&self.times, &[("times", &times), ("what", &what)]),
        };
        let Some(on) = line.on else {
            return Some(what);
        };
        let month = self.months.get(usize::from(u8::from(on.month())) - 1)?;
        let day = on.day().to_string();
        let places = [("day", day.as_str()), ("month", month), ("what", &what)];
        Some(filled(&self.dated, &places))
    }
}

/// The first of these sentences whose places all have a value.
fn richest(
    sentences: &[String],
    line: &Line,
    name: impl Fn(&str, &str) -> String,
) -> Option<String> {
    let sentence = sentences.iter().find(|sentence| {
        let mut places = sentence.split('{').skip(1);
        places.all(|part| {
            let place = part.split('}').next().unwrap_or_default();
            line.with.contains_key(place)
        })
    })?;
    let values = line.with.iter();
    let values: Vec<(&str, String)> = values
        .map(|(setting, value)| (setting.as_str(), name(setting, value)))
        .collect();
    let places: Vec<(&str, &str)> = values
        .iter()
        .map(|(setting, value)| (*setting, value.as_str()))
        .collect();
    Some(filled(sentence, &places))
}

/// Fills each place once, so that a brace inside a value stays as it is.
fn filled(sentence: &str, places: &[(&str, &str)]) -> String {
    let mut written = String::new();
    let mut rest = sentence;
    while let Some((before, after)) = rest.split_once('{') {
        written.push_str(before);
        let found = after.split_once('}').and_then(|(name, after)| {
            let (_, value) = places.iter().find(|(place, _)| *place == name)?;
            Some((value, after))
        });
        if let Some((value, after)) = found {
            written.push_str(value);
            rest = after;
        } else {
            written.push('{');
            rest = after;
        }
    }
    written.push_str(rest);
    written
}
