// SPDX-License-Identifier: Apache-2.0
//! What several answers say of the brand, found by their words and without a model. Two passages say the same when most of
//! their words are the same, a rare word weighing more than a common one, and both are of one tone and both, or neither,
//! say no. The names of the companies do not count: they stand in every passage.

use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The share of the weight of all words of two passages that the shared ones have.
const ALIKE: f64 = 0.5;
/// Words that turn a sentence around, in the languages the judge reads.
const NO: [&str; 30] = [
    "not", "no", "never", "without", "cannot", "lacks", "lack", "missing", "neither", "nor",
    "nicht", "kein", "keine", "keinen", "ohne", "nie", "pas", "sans", "jamais", "aucun", "aucune",
    "sin", "nunca", "ningún", "ninguna", "não", "nao", "sem", "nenhum", "nenhuma",
];
/// The end of `can't`, `won't` and `didn't`, with either mark.
const NOT_SHORT: [&str; 2] = ["n't", "n\u{2019}t"];
/// The same where words are not parted by spaces.
const NO_WITHIN: [&str; 8] = ["不", "没", "無", "ない", "ません", "않", "없", "ไม่"];

/// A passage about the brand.
pub(crate) struct Passage<'a> {
    pub(crate) text: &'a str,
    /// Its tone, as the table writes it.
    pub(crate) tone: Option<&'a str>,
}

/// Whether words of this letter are written without spaces between them.
fn runs_on(letter: char) -> bool {
    matches!(letter, '\u{0e00}'..='\u{0e7f}' | '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}')
}

/// The words of a text. Where no spaces part them, each two letters that follow one another count as one.
fn words(text: &str) -> BTreeSet<String> {
    let lower = text.to_lowercase();
    let mut found = BTreeSet::new();
    for word in lower.split(|letter: char| !letter.is_alphanumeric() && !runs_on(letter)) {
        if word.is_empty() {
            continue;
        }
        if word.chars().any(runs_on) {
            let letters: Vec<char> = word.chars().collect();
            found.extend(letters.windows(2).map(String::from_iter));
        } else {
            found.insert(word.to_owned());
        }
    }
    found
}

fn says_no(text: &str, words: &BTreeSet<String>) -> bool {
    let within = NO_WITHIN.iter().chain(&NOT_SHORT);
    NO.iter().any(|no| words.contains(*no)) || within.into_iter().any(|no| text.contains(no))
}

/// The first passage of a statement, which the others are compared with.
struct Leader {
    weight: f64,
    members: Vec<usize>,
}

/// The passages that say the same, as their places in the list: the statement most of them make first. A passage nobody
/// repeats is a statement of its own.
pub(crate) fn statements(passages: &[Passage<'_>], names: &[String]) -> Vec<Vec<usize>> {
    let names: BTreeSet<String> = names.iter().flat_map(|name| words(name)).collect();
    let read: Vec<BTreeSet<String>> = passages
        .iter()
        .map(|one| &words(one.text) - &names)
        .collect();
    let mut told: BTreeMap<&str, usize> = BTreeMap::new();
    for word in read.iter().flatten() {
        *told.entry(word).or_default() += 1;
    }
    let all = to_float(passages.len());
    let weight = |word: &str| (all / to_float(told.get(word).copied().unwrap_or(1))).ln_1p();
    let sum_of = |words: &BTreeSet<String>| words.iter().map(|word| weight(word)).sum::<f64>();

    // The longest first, so a statement is led by the passage that says most.
    let mut order: Vec<usize> = (0..passages.len()).collect();
    order.sort_by_key(|at| (std::cmp::Reverse(read[*at].len()), *at));
    let mut leaders: Vec<Leader> = Vec::new();
    let mut led: HashMap<(&str, Option<&str>, bool), Vec<usize>> = HashMap::new();
    for at in order {
        let (passage, own) = (&passages[at], &read[at]);
        let no = says_no(passage.text, own);
        let mut shared: BTreeMap<usize, f64> = BTreeMap::new();
        for word in own {
            let having = led.get(&(word.as_str(), passage.tone, no));
            for leader in having.into_iter().flatten() {
                *shared.entry(*leader).or_default() += weight(word);
            }
        }
        let mine = sum_of(own);
        let alike = shared
            .into_iter()
            .map(|(leader, shared)| (leader, shared / (mine + leaders[leader].weight - shared)));
        let best = alike
            .filter(|(_, alike)| *alike >= ALIKE)
            .max_by(|one, other| one.1.total_cmp(&other.1).then(other.0.cmp(&one.0)));
        if let Some((leader, _)) = best {
            leaders[leader].members.push(at);
            continue;
        }
        for word in own {
            let having = led.entry((word.as_str(), passage.tone, no)).or_default();
            having.push(leaders.len());
        }
        leaders.push(Leader {
            weight: mine,
            members: vec![at],
        });
    }
    let mut found: Vec<Vec<usize>> = leaders.into_iter().map(|one| one.members).collect();
    for members in &mut found {
        members.sort_unstable();
    }
    found.sort_by_key(|members| (std::cmp::Reverse(members.len()), members[0]));
    found
}

fn to_float(count: usize) -> f64 {
    u32::try_from(count).map_or(f64::MAX, f64::from)
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    const SET: &str = include_str!("../../../../../tests/judge-set/visibility/set.json");

    fn grouped(given: &[(&str, Option<&str>)]) -> Vec<Vec<usize>> {
        let passages: Vec<Passage<'_>> = given
            .iter()
            .map(|(text, tone)| Passage { text, tone: *tone })
            .collect();
        statements(&passages, &["Acme Booking".to_owned()])
    }

    #[test]
    fn passages_of_the_same_words_are_one_statement() {
        let good = Some("positive");
        let found = grouped(&[
            ("Acme Booking is praised for its text reminders", good),
            ("Birch has rosters", good),
            ("praised for its text reminders", good),
            ("Acme is praised for its simple text reminders", good),
        ]);
        assert_eq!(found, [vec![0, 2, 3], vec![1]]);
    }

    #[test]
    fn a_no_and_another_tone_make_another_statement() {
        let same = "support answers at the weekend";
        let found = grouped(&[
            (same, Some("positive")),
            ("support never answers at the weekend", Some("positive")),
            (same, Some("mixed")),
            (same, Some("positive")),
        ]);
        assert_eq!(found, [vec![0, 3], vec![1], vec![2]]);
    }

    #[test]
    fn a_short_not_is_a_no() {
        for no in ["can't", "won\u{2019}t", "didn't", "aren't"] {
            let without = "Acme sends its reminders by text on the evening before";
            let with = format!("Acme {no} sends its reminders by text on the evening before");
            let found = grouped(&[(without, None), (&with, None)]);
            assert_eq!(found, [vec![0], vec![1]], "{no}");
        }
    }

    #[test]
    fn languages_without_spaces_are_read_by_pairs_of_letters() {
        let found = grouped(&[
            ("予約が簡単にできます", None),
            ("予約が簡単にできますね", None),
            ("予約が簡単ではない", None),
            ("料金が高い", None),
        ]);
        assert_eq!(found[0], [0, 1], "{found:?}");
        let with_a_no = found.iter().find(|members| members.contains(&2));
        assert_eq!(with_a_no, Some(&vec![2]), "a no stands alone");
    }

    /// The labelled answers say what each company offers in several frames. What is left without the frame is what a
    /// passage says.
    fn said<'a>(passage: &'a str, names: &[String]) -> &'a str {
        let mut left = passage;
        for name in names {
            left = left
                .strip_prefix(name.as_str())
                .unwrap_or(left)
                .trim_start();
        }
        for frame in ["offers ", "which covers ", "a "] {
            left = left.strip_prefix(frame).unwrap_or(left);
        }
        left
    }

    #[test]
    fn on_the_labelled_answers_each_statement_says_one_thing() {
        let set: Value = serde_json::from_str(SET).expect("the labelled set");
        let companies = set["companies"].as_object().expect("companies");
        let names = |company: &str| -> Vec<String> {
            let names = companies[company]["names"].as_array();
            let names = names.into_iter().flatten().filter_map(Value::as_str);
            names.map(str::to_owned).collect()
        };
        let all: Vec<String> = companies.keys().flat_map(|one| names(one)).collect();
        let mut repeated = (0, 0);
        for company in companies.keys() {
            let labels = set["answers"].as_array().into_iter().flatten();
            let labels =
                labels.flat_map(|answer| answer["labels"].as_array().into_iter().flatten());
            let passages: Vec<Passage<'_>> = labels
                .filter(|label| label["company"] == *company && label["state"] == "named")
                .filter_map(|label| {
                    Some(Passage {
                        text: label["evidence"].as_str()?,
                        tone: label["tone"].as_str(),
                    })
                })
                .collect();
            let own = names(company);
            for members in statements(&passages, &all) {
                if members.len() < 2 {
                    continue;
                }
                repeated = (repeated.0 + 1, repeated.1 + members.len());
                let mut things: BTreeSet<&str> = members
                    .iter()
                    .map(|at| said(passages[*at].text, &own))
                    .collect();
                // A list of the main options holds the names alone, so its order does not matter.
                things.retain(|thing| !all.iter().any(|name| thing.contains(name.as_str())));
                assert!(things.len() <= 1, "{company}: {things:?}");
            }
        }
        assert!(repeated.0 >= 60 && repeated.1 >= 350, "{repeated:?}");
    }
}
