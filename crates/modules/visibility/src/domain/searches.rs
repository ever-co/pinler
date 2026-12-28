// SPDX-License-Identifier: Apache-2.0
//! The searches engines ran for their answers: the phrases, and the words they add to a prompt or leave out of it.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_answer_text::keys::query_key;
use uuid::Uuid;

/// Words that carry no meaning of their own, as the keys write them, by language.
const SMALL_WORDS: [(&str, &str); 7] = [
    (
        "en",
        "a an and are as at be by can do does for from how i in is it its me my of on or our should that the there \
         these this to we what when where which who why will with would you your",
    ),
    (
        "de",
        "als am an auf aus bei das dem den der des die ein eine einem einen einer es fur gibt ich im in ist kann man \
         mein mit nach oder sind soll und vom von was welche welcher welches wer wie wir wo zu zum zur",
    ),
    (
        "es",
        "a al como con cual cuales de del donde el en es esta hay la las lo los me mi o para por que quien se son su \
         un una y",
    ),
    (
        "fr",
        "a au aux avec ce comment dans de des du elle en est et il je la le les ma mes mon ou par pour quel quelle \
         quelles quels qui que sont sur un une y",
    ),
    (
        "it",
        "a ai al che chi come con cosa da dei del della delle di dove e gli i il in la le lo mi mio o per quale quali \
         si sono su un una",
    ),
    (
        "nl",
        "aan als bij dat de der die een en er het hoe ik in is kan me met mijn naar of om op te van voor waar wat \
         welke wie zijn",
    ),
    (
        "pt",
        "a ao as com como da das de do dos e em eu me meu na nas no nos o onde os ou para por qual quais que quem se \
         sao um uma",
    ),
];

/// How often the answers of one prompt came with one phrase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Searched {
    pub(crate) prompt: Uuid,
    pub(crate) phrase: String,
    pub(crate) answers: i64,
    /// Those of them that were read for the brand.
    pub(crate) read: i64,
    pub(crate) naming_brand: i64,
}

/// A phrase over all prompts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Phrase {
    pub(crate) text: String,
    pub(crate) answers: i64,
    pub(crate) read: i64,
    pub(crate) naming_brand: i64,
    pub(crate) prompts: usize,
}

/// A word that phrases add to their prompts or leave out, and for how many prompts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Word {
    pub(crate) word: String,
    pub(crate) prompts: usize,
}

/// A prompt to compare its phrases with.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Asked<'a> {
    pub(crate) text: &'a str,
    pub(crate) language: &'a str,
}

/// The phrases of all prompts, the ones behind most answers first.
pub(crate) fn phrases(searched: &[Searched]) -> Vec<Phrase> {
    let mut found: BTreeMap<&str, Phrase> = BTreeMap::new();
    for one in searched {
        let phrase = found.entry(&one.phrase).or_default();
        phrase.answers += one.answers;
        phrase.read += one.read;
        phrase.naming_brand += one.naming_brand;
        phrase.prompts += 1;
    }
    let mut found: Vec<Phrase> = found
        .into_iter()
        .map(|(text, phrase)| Phrase {
            text: text.to_owned(),
            ..phrase
        })
        .collect();
    found.sort_by(|one, other| {
        let most = other.answers.cmp(&one.answers);
        most.then_with(|| one.text.cmp(&other.text))
    });
    found
}

fn small_words(language: &str) -> BTreeSet<&'static str> {
    let short = language.split(['-', '_']).next().unwrap_or(language);
    SMALL_WORDS
        .iter()
        .filter(|(of, _)| short.eq_ignore_ascii_case(of))
        .flat_map(|(_, words)| words.split_whitespace())
        .collect()
}

fn ranked(found: BTreeMap<String, usize>) -> Vec<Word> {
    let mut found: Vec<Word> = found
        .into_iter()
        .map(|(word, prompts)| Word { word, prompts })
        .collect();
    found.sort_by(|one, other| {
        let most = other.prompts.cmp(&one.prompts);
        most.then_with(|| one.word.cmp(&other.word))
    });
    found
}

/// The words the phrases of each prompt add to it, and the words of it that none of its phrases has. Small words of the
/// prompt's language are left out.
pub(crate) fn words(
    searched: &[Searched],
    asked: &BTreeMap<Uuid, Asked<'_>>,
) -> (Vec<Word>, Vec<Word>) {
    let mut phrases: BTreeMap<Uuid, BTreeSet<&str>> = BTreeMap::new();
    for one in searched {
        let words = phrases.entry(one.prompt).or_default();
        words.extend(one.phrase.split_whitespace());
    }
    let mut added: BTreeMap<String, usize> = BTreeMap::new();
    let mut left_out: BTreeMap<String, usize> = BTreeMap::new();
    for (prompt, searched) in &phrases {
        let Some(asked) = asked.get(prompt) else {
            continue;
        };
        let small = small_words(asked.language);
        let key = query_key(asked.text);
        let own: BTreeSet<&str> = key.split_whitespace().collect();
        for word in searched
            .difference(&own)
            .filter(|word| !small.contains(*word))
        {
            *added.entry((*word).to_owned()).or_default() += 1;
        }
        for word in own
            .difference(searched)
            .filter(|word| !small.contains(*word))
        {
            *left_out.entry((*word).to_owned()).or_default() += 1;
        }
    }
    (ranked(added), ranked(left_out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn searched(prompt: u128, phrase: &str, answers: i64, naming_brand: i64) -> Searched {
        Searched {
            prompt: Uuid::from_u128(prompt),
            phrase: phrase.to_owned(),
            answers,
            read: answers,
            naming_brand,
        }
    }

    #[test]
    fn a_phrase_counts_over_its_prompts_and_the_most_used_stands_first() {
        let found = phrases(&[
            searched(1, "salon software", 4, 1),
            searched(2, "salon software", 3, 2),
            searched(1, "booking app reviews", 5, 5),
        ]);
        assert_eq!(found[0].text, "salon software");
        assert_eq!(
            (found[0].answers, found[0].naming_brand, found[0].prompts),
            (7, 3, 2)
        );
        assert_eq!(found[0].read, 7);
        assert_eq!(found[1].text, "booking app reviews");
    }

    #[test]
    fn words_are_compared_with_the_prompt_without_its_small_words() {
        let asked = BTreeMap::from([
            (
                Uuid::from_u128(1),
                Asked {
                    text: "Which is the best booking app for a salon?",
                    language: "en",
                },
            ),
            (
                Uuid::from_u128(2),
                Asked {
                    text: "Software für Terminbuchung im Salon",
                    language: "de-AT",
                },
            ),
        ]);
        let (added, left_out) = words(
            &[
                searched(1, "best salon booking app 2026", 3, 1),
                searched(1, "salon app reviews", 2, 0),
                searched(2, "salon software reviews", 9, 0),
                searched(3, "a prompt that is gone", 1, 0),
            ],
            &asked,
        );
        let told = |words: &[Word]| -> Vec<(String, usize)> {
            words
                .iter()
                .map(|one| (one.word.clone(), one.prompts))
                .collect()
        };
        assert_eq!(
            told(&added),
            [("reviews".to_owned(), 2), ("2026".to_owned(), 1)]
        );
        assert_eq!(told(&left_out), [("terminbuchung".to_owned(), 1)]);
    }

    #[test]
    fn a_language_without_a_list_keeps_all_words() {
        let asked = BTreeMap::from([(
            Uuid::from_u128(1),
            Asked {
                text: "de beste app",
                language: "xx",
            },
        )]);
        let (_, left_out) = words(&[searched(1, "app", 1, 0)], &asked);
        assert_eq!(left_out.len(), 2);
    }
}
