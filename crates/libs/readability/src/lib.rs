// SPDX-License-Identifier: Apache-2.0
//! How easy an English text is to read: the Flesch-Kincaid grade, the Flesch reading ease, its long sentences, and what
//! to change first.
//!
//! Plain text, Markdown and HTML are read alike: markup, addresses and e-mail addresses are taken out before anything is
//! counted. The figures are estimates for English. Each step takes time in line with the length of the text, since any
//! visitor may send one. The cases in `tests/golden/public-tools` hold what the old tool answered.

mod markup;
mod patterns;
mod sentences;
mod syllables;
mod tips;

use ever_pinler_stable_json::number;
use ever_pinler_text_rules::characters::is_letter_or_number;
use serde::{Serialize, Serializer};

pub use syllables::count_syllables;

use sentences::Sentence;
use tips::{Findings, tips};

const WORDS_PER_MINUTE: usize = 238;
/// A sentence with more words than this is long.
const LONG_SENTENCE_WORDS: usize = 25;
const LONG_SENTENCES_SHOWN: usize = 10;

/// How easy a text is, in words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Band {
    /// An ease of 90 or more.
    #[serde(rename = "very easy")]
    VeryEasy,
    /// 80 or more.
    Easy,
    /// 70 or more.
    #[serde(rename = "fairly easy")]
    FairlyEasy,
    /// 60 or more.
    Plain,
    /// 50 or more.
    #[serde(rename = "fairly hard")]
    FairlyHard,
    /// 30 or more.
    Hard,
    /// Below 30.
    #[serde(rename = "very hard")]
    VeryHard,
}

impl Band {
    fn of(ease: f64) -> Self {
        match ease {
            90.0.. => Self::VeryEasy,
            80.0.. => Self::Easy,
            70.0.. => Self::FairlyEasy,
            60.0.. => Self::Plain,
            50.0.. => Self::FairlyHard,
            30.0.. => Self::Hard,
            _ => Self::VeryHard,
        }
    }
}

/// A sentence to split.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LongSentence {
    /// The sentence without its markup.
    pub text: String,
    /// How many words it has.
    pub words: usize,
}

/// What a text is like. A text without words has zeros, no band and no tips.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// Words.
    pub words: usize,
    /// Sentences.
    pub sentences: usize,
    /// Syllables, estimated for English.
    pub syllables: usize,
    /// Letters and digits inside words.
    pub characters: usize,
    /// Paragraphs that hold words.
    pub paragraphs: usize,
    /// The school grade that reads it, to one decimal.
    #[serde(serialize_with = "figure")]
    pub flesch_kincaid_grade: f64,
    /// The reading ease, to one decimal. 100 is very easy.
    #[serde(serialize_with = "figure")]
    pub flesch_reading_ease: f64,
    /// Words in a sentence, to one decimal.
    #[serde(serialize_with = "figure")]
    pub average_sentence_length: f64,
    /// Syllables in a word, to two decimals.
    #[serde(serialize_with = "figure")]
    pub average_syllables_per_word: f64,
    /// The first ten sentences with more than 25 words.
    pub long_sentences: Vec<LongSentence>,
    /// How many such sentences there are.
    pub long_sentence_count: usize,
    /// Words of three syllables or more, apart from those that reach three only by an ending.
    pub complex_words: usize,
    /// Phrases that look passive.
    pub passive_hints: usize,
    /// Minutes to read it, rounded up.
    pub reading_minutes: usize,
    /// The reading ease in words.
    pub band: Option<Band>,
    /// What to change, the most useful first.
    pub tips: Vec<String>,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "the form serde calls it in"
)]
fn figure<S: Serializer>(figure: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    number(*figure).serialize(serializer)
}

/// Measures how easy a text is to read.
#[must_use]
pub fn analyze(text: &str) -> Report {
    let plain = markup::without_markup(text);
    let paragraphs = sentences::paragraphs(&plain);
    let sentences: Vec<&Sentence> = paragraphs.iter().flatten().collect();
    if sentences.is_empty() {
        return Report::default();
    }
    let every_word = || sentences.iter().flat_map(|sentence| sentence.words());
    let words = every_word().count();
    let syllables = every_word().map(count_syllables).sum();
    let words_per_sentence = ratio(words, sentences.len());
    let syllables_per_word = ratio(syllables, words);
    let grade = 0.39 * words_per_sentence + 11.8 * syllables_per_word - 15.59;
    let ease = 206.835 - 1.015 * words_per_sentence - 84.6 * syllables_per_word;
    let long = || sentences.iter().filter(|sentence| sentence.is_long());
    let passive = sentences
        .iter()
        .flat_map(|sentence| sentence.passive_phrases());
    let passive: Vec<&str> = passive.collect();
    let letters = |word: &str| {
        word.chars()
            .filter(|sign| is_letter_or_number(*sign))
            .count()
    };
    let report = Report {
        words,
        sentences: sentences.len(),
        syllables,
        characters: every_word().map(letters).sum(),
        paragraphs: paragraphs.len(),
        flesch_kincaid_grade: rounded(grade, 10.0),
        flesch_reading_ease: rounded(ease, 10.0),
        average_sentence_length: rounded(words_per_sentence, 10.0),
        average_syllables_per_word: rounded(syllables_per_word, 100.0),
        long_sentences: long()
            .take(LONG_SENTENCES_SHOWN)
            .map(|long| long.shown())
            .collect(),
        long_sentence_count: long().count(),
        complex_words: every_word()
            .filter(|word| syllables::is_complex(word))
            .count(),
        passive_hints: passive.len(),
        reading_minutes: words.div_ceil(WORDS_PER_MINUTE),
        band: Some(Band::of(ease)),
        tips: Vec::new(),
    };
    let findings = Findings {
        report: &report,
        passive: &passive,
    };
    Report {
        tips: tips(&findings),
        ..report
    }
}

/// One count over another, neither of them zero.
fn ratio(count: usize, of: usize) -> f64 {
    let as_figure = |count: usize| f64::from(u32::try_from(count).unwrap_or(u32::MAX));
    as_figure(count) / as_figure(of)
}

/// Rounds to tenths (10) or hundredths (100).
fn rounded(value: f64, parts: f64) -> f64 {
    whole(value * parts) / parts
}

/// The nearest whole number. Halfway between two it is the higher one, below zero too.
fn whole(value: f64) -> f64 {
    let below = value.floor();
    if value - below >= 0.5 {
        below + 1.0
    } else {
        below
    }
}
