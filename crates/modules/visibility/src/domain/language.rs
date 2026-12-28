// SPDX-License-Identifier: Apache-2.0
//! The language a prompt is written in, found from its own words when it is saved. Nothing is sent anywhere: the script
//! of its letters, a few letters only some languages use and their most common short words decide. A text that shows no
//! clear language keeps the language of its market, and a language that a market of the project names keeps the region
//! of that market, such as `pt-BR`.

use std::collections::BTreeMap;

/// Common short words of each language written in Latin letters.
const WORDS: [(&str, &[&str]); 12] = [
    (
        "en",
        &[
            "the", "what", "which", "where", "who", "how", "is", "are", "for", "with", "of", "and",
            "to", "near", "my", "can", "does", "should", "best", "good", "or",
        ],
    ),
    (
        "de",
        &[
            "der", "die", "das", "und", "ist", "sind", "für", "mit", "welche", "welcher",
            "welches", "wie", "wo", "wer", "beste", "besten", "ein", "eine", "einen", "mein",
            "kann", "nach", "bei", "von", "zum", "zur", "nicht", "ich", "gibt", "es", "oder",
            "den", "dem",
        ],
    ),
    (
        "fr",
        &[
            "le",
            "la",
            "les",
            "des",
            "du",
            "et",
            "est",
            "sont",
            "pour",
            "avec",
            "quel",
            "quelle",
            "quels",
            "quelles",
            "comment",
            "où",
            "qui",
            "meilleur",
            "meilleure",
            "une",
            "mon",
            "peut",
            "dans",
            "sur",
            "pas",
            "je",
            "au",
            "aux",
            "ou",
        ],
    ),
    (
        "es",
        &[
            "el", "los", "las", "del", "y", "es", "son", "para", "con", "cuál", "cuáles", "cómo",
            "dónde", "quién", "mejor", "mejores", "una", "mi", "puede", "por", "yo", "al", "qué",
            "hay",
        ],
    ),
    (
        "it",
        &[
            "il", "lo", "gli", "della", "dei", "delle", "è", "sono", "per", "quale", "quali",
            "dove", "chi", "migliore", "migliori", "mio", "può", "nel", "nella", "non", "io",
            "che", "ci",
        ],
    ),
    (
        "pt",
        &[
            "o", "os", "do", "da", "dos", "das", "é", "são", "qual", "quais", "onde", "quem",
            "melhor", "melhores", "um", "uma", "meu", "pode", "na", "não", "eu", "em", "com",
        ],
    ),
    (
        "nl",
        &[
            "het", "een", "zijn", "voor", "welke", "hoe", "waar", "wie", "mijn", "kan", "van",
            "niet", "ik", "bij", "op", "beste", "wat",
        ],
    ),
    (
        "sv",
        &[
            "och", "är", "för", "med", "vilken", "vilka", "hur", "var", "vem", "bästa", "min",
            "kan", "av", "inte", "jag", "på", "ett", "en",
        ],
    ),
    (
        "da",
        &[
            "og", "er", "for", "med", "hvilken", "hvilke", "hvordan", "hvor", "hvem", "bedste",
            "min", "kan", "af", "ikke", "jeg", "på", "et",
        ],
    ),
    (
        "pl",
        &[
            "i",
            "jest",
            "są",
            "dla",
            "z",
            "który",
            "która",
            "jak",
            "gdzie",
            "kto",
            "najlepszy",
            "najlepsza",
            "mój",
            "może",
            "w",
            "nie",
            "na",
            "czy",
        ],
    ),
    (
        "tr",
        &[
            "ve", "bir", "için", "ile", "hangi", "nasıl", "nerede", "kim", "en", "iyi", "benim",
            "mi", "mı", "değil", "ne",
        ],
    ),
    (
        "fi",
        &[
            "ja", "on", "ovat", "mikä", "mitkä", "miten", "missä", "kuka", "paras", "minun", "voi",
            "ei", "kanssa",
        ],
    ),
];

/// Letters only a few languages use, each a strong sign of its language.
const LETTERS: [(char, &str); 6] = [
    ('ß', "de"),
    ('ñ', "es"),
    ('¿', "es"),
    ('ã', "pt"),
    ('õ', "pt"),
    ('ł', "pl"),
];

/// What a sign of a letter or a word weighs.
const LETTER_WEIGHT: u32 = 3;

/// The language of a script that only one language of the list uses, or the most common one of the script.
fn script_language(letter: char) -> Option<&'static str> {
    let language = match letter {
        '\u{3040}'..='\u{30ff}' => "ja",
        '\u{ac00}'..='\u{d7af}' | '\u{1100}'..='\u{11ff}' => "ko",
        '\u{4e00}'..='\u{9fff}' => "zh",
        '\u{0400}'..='\u{04ff}' => "ru",
        '\u{0600}'..='\u{06ff}' => "ar",
        '\u{0590}'..='\u{05ff}' => "he",
        '\u{0370}'..='\u{03ff}' => "el",
        '\u{0e00}'..='\u{0e7f}' => "th",
        '\u{0900}'..='\u{097f}' => "hi",
        _ => return None,
    };
    Some(language)
}

/// The base of a language tag: `pt` of `pt-BR`.
fn base(tag: &str) -> &str {
    tag.split('-').next().unwrap_or(tag)
}

/// The language of a text written outside Latin letters, by the script most of its letters are in. Japanese text mixes
/// kana with Chinese characters, so any kana makes it Japanese.
fn by_script(text: &str) -> Option<&'static str> {
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    for letter in text.chars() {
        if let Some(language) = script_language(letter) {
            *counts.entry(language).or_default() += 1;
        }
    }
    if counts.contains_key("ja") {
        return Some("ja");
    }
    let letters = text.chars().filter(|letter| letter.is_alphabetic()).count();
    let (language, count) = counts.into_iter().max_by_key(|(_, count)| *count)?;
    (count * 2 >= letters).then_some(language)
}

/// The language of a text in Latin letters with the highest score, when one stands above every other.
fn by_words(text: &str) -> Option<&'static str> {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|letter: char| !letter.is_alphabetic())
        .filter(|word| !word.is_empty())
        .collect();
    let mut scores: BTreeMap<&'static str, u32> = BTreeMap::new();
    for (language, common) in WORDS {
        let hits = words.iter().filter(|word| common.contains(word)).count();
        let hits = u32::try_from(hits).unwrap_or(u32::MAX);
        *scores.entry(language).or_default() += hits;
    }
    for (letter, language) in LETTERS {
        if lower.contains(letter) {
            *scores.entry(language).or_default() += LETTER_WEIGHT;
        }
    }
    let best = scores.values().copied().max().filter(|best| *best > 0)?;
    let mut leaders = scores.into_iter().filter(|(_, score)| *score == best);
    let (language, _) = leaders.next()?;
    leaders.next().is_none().then_some(language)
}

/// The language a prompt is written in. `markets` are the languages the project's markets name; `fallback` is the
/// language of the prompt's own market, kept when the text shows no clear language.
pub(crate) fn found(text: &str, markets: &[&str], fallback: &str) -> String {
    let Some(language) = by_script(text).or_else(|| by_words(text)) else {
        return fallback.to_owned();
    };
    if base(fallback) == language {
        return fallback.to_owned();
    }
    let market = markets.iter().find(|market| base(market) == language);
    market.map_or_else(|| language.to_owned(), |market| (*market).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_of_a_prompt_tell_its_language() {
        let markets = ["en", "de", "pt-BR"];
        let cases = [
            ("Which cafes in Portland roast their own coffee?", "en"),
            (
                "Welches Café in Portland röstet seinen eigenen Kaffee?",
                "de",
            ),
            ("Wo gibt es den besten Kaffee am Hafen?", "de"),
            ("Quel est le meilleur café près du port ?", "fr"),
            ("¿Cuál es la mejor cafetería cerca del puerto?", "es"),
            ("Qual é o melhor café perto do porto?", "pt-BR"),
            ("港の近くで一番おいしいカフェはどこですか", "ja"),
            ("Какое кафе лучше всего у гавани?", "ru"),
        ];
        for (text, language) in cases {
            assert_eq!(found(text, &markets, "en"), language, "{text}");
        }
    }

    #[test]
    fn a_text_without_a_clear_language_keeps_its_market() {
        assert_eq!(found("Acme CRM pricing", &["en", "de"], "de"), "de");
        assert_eq!(found("Harbor Cafe Portland", &[], "en-GB"), "en-GB");
        assert_eq!(
            found("Best clam chowder in Maine", &["en-GB"], "en-GB"),
            "en-GB"
        );
    }
}
