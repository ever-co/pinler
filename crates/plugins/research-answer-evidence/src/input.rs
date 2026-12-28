// SPDX-License-Identifier: Apache-2.0
//! What a person pasted, checked field by field.

use ever_pinler_core::contract::Answer;
use ever_pinler_supplier_evidence::{Citation, InputCheck, is_blank, is_moment};
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::length::characters;
use serde_json::{Map, Value};

/// A field of the form.
pub(crate) struct Entry {
    /// Its name in the input.
    pub name: &'static str,
    /// What a person reads beside it.
    pub label: &'static str,
    /// The longest text it takes.
    longest: usize,
}

const fn entry(name: &'static str, label: &'static str, longest: usize) -> Entry {
    Entry {
        name,
        label,
        longest,
    }
}

pub(crate) const PROMPT: Entry = entry("prompt", "Buyer question", 4_000);
pub(crate) const ENGINE: Entry = entry("engine", "Observed answer engine", 100);
pub(crate) const MODEL: Entry = entry("model", "Observed model (if supplied by the engine)", 200);
pub(crate) const ANSWER: Entry = entry("answer", "Captured answer", 200_000);
pub(crate) const CITATIONS: Entry = entry("citations", "Citation URLs (one per line)", 80_000);
pub(crate) const BRAND: Entry = entry("brand", "Brand name to match", 200);
/// Its length is that of a moment.
pub(crate) const OBSERVED_AT: Entry = entry("observedAt", "Observation time (ISO 8601)", 100);

/// The most sources. Each one becomes a finding with the whole question, so thousands of short addresses would make a
/// result no run may have.
const MOST_SOURCES: usize = 300;

/// A checked input.
#[derive(Debug)]
pub(crate) struct Pasted<'a> {
    pub prompt: &'a str,
    pub engine: &'a str,
    pub model: Option<&'a str>,
    /// As it was pasted, because the places of the sources count its characters.
    pub answer: &'a str,
    /// Nothing means that nobody gave a list, which is not the same as an empty one.
    pub citations: Option<Vec<Citation>>,
    pub brand: Option<&'a str>,
    pub comparison: Option<&'a Value>,
    pub observed_at: Option<&'a str>,
}

impl<'a> Pasted<'a> {
    /// Reads the whole input.
    pub(crate) fn read(input: &'a Map<String, Value>) -> Answer<Self> {
        Self::checked(InputCheck::new(input), true)
    }

    /// Checks what is filled in. A required field may still be empty: the client of the contract refuses that with the
    /// sentence it has for every provider.
    pub(crate) fn check(input: &'a Map<String, Value>) -> Answer<()> {
        Self::checked(InputCheck::new(input), false).map(drop)
    }

    fn checked(mut check: InputCheck<'a>, is_whole: bool) -> Answer<Self> {
        let mut required = |entry: &Entry| {
            let is_open = !is_whole && is_blank(check.value(entry.name));
            if is_open {
                ""
            } else {
                check.text(entry.name, entry.label, entry.longest)
            }
        };
        let (prompt, engine) = (required(&PROMPT), required(&ENGINE));
        required(&ANSWER);
        let pasted = Self {
            prompt,
            engine,
            model: optional(&mut check, &MODEL),
            answer: check
                .value(ANSWER.name)
                .and_then(Value::as_str)
                .unwrap_or_default(),
            citations: citations(&mut check),
            brand: optional(&mut check, &BRAND),
            comparison: check.value("comparisonDomains"),
            observed_at: moment(&mut check),
        };
        check.end().map(|()| pasted)
    }
}

/// A text that may be left out, without the spaces around it.
fn optional<'a>(check: &mut InputCheck<'a>, entry: &Entry) -> Option<&'a str> {
    let is_given = !is_blank(check.value(entry.name));
    is_given.then(|| check.text(entry.name, entry.label, entry.longest))
}

/// The sources: one address in each line, or a list of addresses and objects.
fn citations(check: &mut InputCheck<'_>) -> Option<Vec<Citation>> {
    let Entry { label, longest, .. } = CITATIONS;
    let sources = match check.value(CITATIONS.name)? {
        Value::Null => return None,
        Value::String(lines) if characters(lines) <= longest => {
            let lines = lines.split('\n').map(trim);
            let lines = lines.filter(|line| !line.is_empty());
            lines.take(MOST_SOURCES + 1).map(Citation::of).collect()
        }
        Value::String(_) => {
            check.refuse(format!("{label}: use at most {longest} characters."));
            return None;
        }
        Value::Array(sources) => {
            let sources = sources.iter().take(MOST_SOURCES + 1);
            sources.map(Citation::read).collect::<Vec<_>>()
        }
        _ => {
            check.refuse(format!("{label}: enter a text."));
            return None;
        }
    };
    if sources.len() > MOST_SOURCES {
        check.refuse(format!("{label}: use at most {MOST_SOURCES} sources."));
        return None;
    }
    Some(sources)
}

fn moment<'a>(check: &mut InputCheck<'a>) -> Option<&'a str> {
    let value = check.value(OBSERVED_AT.name);
    if is_blank(value) {
        return None;
    }
    let moment = value.and_then(Value::as_str).map(trim);
    let moment = moment.filter(|moment| is_moment(moment));
    if moment.is_none() {
        let label = OBSERVED_AT.label;
        check.refuse(format!(
            "{label}: enter a date and a time with its offset, such as 2026-12-08T09:00:00Z."
        ));
    }
    moment
}
