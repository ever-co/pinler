// SPDX-License-Identifier: Apache-2.0
//! A rough monthly volume of a prompt, never one number. It starts from the monthly searches of the keyword phrases that
//! match the prompt, from the newest keyword research of the project, and keeps a share of them, as only some of the
//! people who search a phrase ask an answer engine instead. A phrase matches when the prompt holds every one of its
//! words, or when an answer engine made that very search while answering the prompt.

use std::collections::BTreeSet;

use ever_pinler_text_rules::words::text_key;

/// The share of the least searched matching phrase taken as the low end, in percent.
pub(crate) const LOW_SHARE: u64 = 5;
/// The share of the most searched matching phrase taken as the high end, in percent.
pub(crate) const HIGH_SHARE: u64 = 25;
/// The fewest words of a phrase that the words of the prompt can match: one word alone says little about a question.
const FEWEST_WORDS: usize = 2;

/// A keyword phrase with its monthly searches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Phrase {
    pub(crate) text: String,
    pub(crate) searches: u64,
}

/// How a phrase came to match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Matched {
    /// The prompt holds every word of the phrase.
    PromptWords,
    /// An answer engine made this search while answering the prompt.
    EngineSearch,
}

impl Matched {
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::PromptWords => "prompt_words",
            Self::EngineSearch => "engine_search",
        }
    }
}

/// A phrase that matches, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Match {
    pub(crate) phrase: Phrase,
    pub(crate) by: Matched,
}

/// A band of monthly asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Band {
    pub(crate) low: u64,
    pub(crate) high: u64,
}

fn words(text: &str) -> BTreeSet<String> {
    let key = text_key(text);
    key.split(' ')
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn matched_by(
    phrase: &str,
    prompt: &BTreeSet<String>,
    engine_keys: &BTreeSet<String>,
) -> Option<Matched> {
    if engine_keys.contains(&text_key(phrase)) {
        return Some(Matched::EngineSearch);
    }
    let own = words(phrase);
    let held = own.len() >= FEWEST_WORDS && own.is_subset(prompt);
    held.then_some(Matched::PromptWords)
}

/// The phrases that match the prompt, each once, the most searched first and then by text.
pub(crate) fn matches(prompt: &str, searches: &[String], phrases: &[Phrase]) -> Vec<Match> {
    let prompt = words(prompt);
    let engine_keys: BTreeSet<String> = searches.iter().map(|search| text_key(search)).collect();
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for phrase in phrases {
        let key = text_key(&phrase.text);
        if key.is_empty() || !seen.insert(key) {
            continue;
        }
        if let Some(by) = matched_by(&phrase.text, &prompt, &engine_keys) {
            found.push(Match {
                phrase: phrase.clone(),
                by,
            });
        }
    }
    found.sort_by(|one, other| {
        let searches = other.phrase.searches.cmp(&one.phrase.searches);
        searches.then_with(|| one.phrase.text.cmp(&other.phrase.text))
    });
    found
}

/// From a share of the least searched matching phrase up to a share of the most searched one; nothing without a match.
pub(crate) fn band(found: &[Match]) -> Option<Band> {
    let least = found.iter().map(|one| one.phrase.searches).min()?;
    let most = found.iter().map(|one| one.phrase.searches).max()?;
    let low = least.saturating_mul(LOW_SHARE) / 100;
    let high = most.saturating_mul(HIGH_SHARE).div_ceil(100);
    Some(Band { low, high })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phrase(text: &str, searches: u64) -> Phrase {
        Phrase {
            text: text.to_owned(),
            searches,
        }
    }

    #[test]
    fn a_phrase_matches_by_the_words_of_the_prompt_or_by_a_search_of_an_engine() {
        let phrases = [
            phrase("salon booking app", 880),
            phrase("Salon Booking App", 10),
            phrase("salon booking app reviews", 170),
            phrase("booking", 12_000),
            phrase("barber booking app", 320),
            phrase("best salon app 2026", 40),
            phrase("", 5),
        ];
        let searches = ["Salon booking app reviews?".to_owned()];
        let found = matches("Best salon booking app", &searches, &phrases);
        let read: Vec<(&str, u64, Matched)> = found
            .iter()
            .map(|one| (one.phrase.text.as_str(), one.phrase.searches, one.by))
            .collect();
        assert_eq!(
            read,
            [
                ("salon booking app", 880, Matched::PromptWords),
                ("salon booking app reviews", 170, Matched::EngineSearch),
                ("best salon app 2026", 40, Matched::PromptWords),
            ],
            "the first of two spellings counts, one word alone and other words do not"
        );
        assert_eq!(band(&found), Some(Band { low: 2, high: 220 }));
    }

    #[test]
    fn one_phrase_still_gives_a_range_and_none_gives_nothing() {
        let found = matches(
            "Best salon booking app",
            &[],
            &[phrase("salon booking app", 880)],
        );
        assert_eq!(band(&found), Some(Band { low: 44, high: 220 }));
        assert_eq!(band(&found[..0]), None);
        let odd = matches("salon app", &[], &[phrase("salon app", 3)]);
        assert_eq!(
            band(&odd),
            Some(Band { low: 0, high: 1 }),
            "the high end rounds up"
        );
    }
}
