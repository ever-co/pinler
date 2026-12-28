// SPDX-License-Identifier: Apache-2.0
//! Looks for many phrases in a text at once, whole words at a time. However many phrases there are, a text is walked once.

use std::collections::{BTreeSet, HashMap};

use ever_pinler_text_rules::words::words as normal;

use super::said::VALUE;

/// The words of a line in one form, in the stretches between its values. No phrase goes over a value.
pub(super) struct Plain(Vec<String>);

impl Plain {
    pub(super) fn of(typed: &str) -> Self {
        Self(typed.split(VALUE).map(normal).collect())
    }
}

/// Phrases that are looked for.
pub(super) struct Phrases<'a> {
    written: Vec<&'a str>,
    /// Under the first word of each phrase: its place in the list, and the words behind that one.
    by_first: HashMap<String, Vec<(usize, Vec<String>)>>,
}

impl<'a> Phrases<'a> {
    pub(super) fn new(phrases: impl IntoIterator<Item = &'a str>) -> Self {
        let written: Vec<&str> = phrases.into_iter().collect();
        let mut by_first: HashMap<String, Vec<_>> = HashMap::new();
        for (index, phrase) in written.iter().enumerate() {
            let normal = normal(phrase);
            let mut words = normal.split(' ').map(str::to_owned);
            if let Some(first) = words.next().filter(|first| !first.is_empty()) {
                let phrases = by_first.entry(first).or_default();
                phrases.push((index, words.collect()));
            }
        }
        Self { written, by_first }
    }

    /// Those that stand in one of the lines, in the order of the list.
    pub(super) fn in_lines(&self, lines: &[Plain]) -> Vec<&'a str> {
        let mut found = BTreeSet::new();
        for stretch in lines.iter().flat_map(|line| &line.0) {
            let words: Vec<&str> = stretch.split(' ').collect();
            for (at, word) in words.iter().enumerate() {
                let Some(phrases) = self.by_first.get(*word) else {
                    continue;
                };
                let is_here = |rest: &[String]| {
                    let there = words.get(at + 1..=at + rest.len());
                    there.is_some_and(|there| there == rest)
                };
                let here = phrases.iter().filter(|(_, rest)| is_here(rest));
                found.extend(here.map(|(index, _)| *index));
            }
        }
        found.into_iter().map(|index| self.written[index]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_words_are_found_in_the_order_of_the_list() {
        let list = ["act now", "free", "act", "100% free", "!!", "now or never"];
        let phrases = Phrases::new(list);
        let found = |lines: &[&str]| {
            let lines: Vec<Plain> = lines.iter().map(|line| Plain::of(line)).collect();
            phrases.in_lines(&lines)
        };
        assert_eq!(found(&["Free! Act... NOW"]), ["act now", "free", "act"]);
        assert_eq!(found(&["It is 100 % free now"]), ["free", "100% free"]);
        assert_eq!(found(&["acts, freely, now or"]), [""; 0]);
        assert_eq!(found(&["act\u{fffc}now or\u{fffc}never"]), ["act"]);
        assert_eq!(found(&["free", "now", "or never, act"]), ["free", "act"]);
        assert_eq!(found(&[]), [""; 0]);
    }
}
