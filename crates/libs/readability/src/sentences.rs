// SPDX-License-Identifier: Apache-2.0
//! Splits a text without markup into paragraphs and sentences.

use ever_pinler_text_rules::characters::{is_space, trim};
use regex::Match;

use crate::markup::shown;
use crate::patterns::{
    HEADING_END, HEADING_MARKER, INITIALS, LIST_MARKER, PASSIVE, QUOTE_MARKER, SENTENCE_END,
    TABLE_DIVIDER, WORD,
};
use crate::{LONG_SENTENCE_WORDS, LongSentence};

/// Never the end of a sentence: titles and Latin shorthand.
const WITHIN_A_SENTENCE: [&str; 26] = [
    "mr", "mrs", "ms", "dr", "prof", "sr", "jr", "st", "mt", "rev", "gen", "col", "capt", "lt",
    "sgt", "vs", "cf", "eg", "ie", "e.g", "i.e", "viz", "approx", "dept", "al", "ca",
];
/// Not the end of a sentence when a number follows, as in "No. 5".
const BEFORE_A_NUMBER: [&str; 9] = ["no", "nos", "vol", "fig", "figs", "pp", "ch", "sec", "art"];
/// The end of a sentence only when the next word starts with a capital letter.
const BEFORE_A_CAPITAL: [&str; 22] = [
    "etc", "inc", "ltd", "co", "corp", "jan", "feb", "mar", "apr", "jun", "jul", "aug", "sep",
    "sept", "oct", "nov", "dec", "a.m", "p.m", "u.s", "u.k", "ph.d",
];
/// Words that end like a participle and are none.
const NO_PARTICIPLES: [&str; 9] = [
    "red", "bed", "shed", "hundred", "sacred", "naked", "wicked", "rugged", "kindred",
];

/// A sentence that has words.
pub(crate) struct Sentence {
    text: String,
    word_count: usize,
}

impl Sentence {
    pub(crate) fn words(&self) -> impl Iterator<Item = &str> {
        WORD.find_iter(&self.text).map(|word| word.as_str())
    }

    pub(crate) fn is_long(&self) -> bool {
        self.word_count > LONG_SENTENCE_WORDS
    }

    pub(crate) fn shown(&self) -> LongSentence {
        LongSentence {
            text: shown(&self.text),
            words: self.word_count,
        }
    }

    /// Phrases such as `was finished`.
    pub(crate) fn passive_phrases(&self) -> impl Iterator<Item = &str> {
        let phrases = PASSIVE.captures_iter(&self.text);
        let phrases = phrases.filter(|phrase| is_participle(&phrase[1]));
        phrases.map(|phrase| phrase.get_match().as_str())
    }
}

fn is_participle(word: &str) -> bool {
    let word = word.to_ascii_lowercase();
    !word.ends_with("eed") && !NO_PARTICIPLES.contains(&word.as_str())
}

/// The sentences of each paragraph that has any.
pub(crate) fn paragraphs(text: &str) -> Vec<Vec<Sentence>> {
    let mut blocks = Blocks::default();
    for line in text.split('\n') {
        blocks.read(line);
    }
    blocks.end_paragraph();
    let sentences = |paragraph: Vec<String>| {
        let sentences = paragraph.iter().flat_map(|segment| sentences(segment));
        sentences.collect::<Vec<Sentence>>()
    };
    let paragraphs = blocks.paragraphs.into_iter().map(sentences);
    paragraphs
        .filter(|sentences| !sentences.is_empty())
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LineKind {
    Heading,
    List,
    Table,
    Text,
}

impl LineKind {
    fn of(line: &str) -> Self {
        if HEADING_MARKER.is_match(line) {
            return Self::Heading;
        }
        if LIST_MARKER.is_match(line) {
            return Self::List;
        }
        if trim(line).starts_with('|') {
            return Self::Table;
        }
        Self::Text
    }

    fn without_marker(self, line: &str) -> String {
        match self {
            Self::Heading => {
                let line = HEADING_MARKER.replace(line, "");
                HEADING_END.replace(&line, "").into_owned()
            }
            Self::List => LIST_MARKER.replace(line, "").into_owned(),
            Self::Table | Self::Text => line.to_owned(),
        }
    }
}

/// A paragraph is a block between blank lines. Inside it headings, list items and table rows stand apart, so a heading
/// without a full stop never joins the next sentence.
#[derive(Default)]
struct Blocks {
    paragraphs: Vec<Vec<String>>,
    segments: Vec<String>,
    lines: Vec<String>,
    /// Whether the last line was a heading or a table row, which nothing continues.
    stands_alone: bool,
}

impl Blocks {
    fn read(&mut self, line: &str) {
        let line = QUOTE_MARKER.replace(line, "");
        if trim(&line).is_empty() || is_ruler(&line) {
            self.end_paragraph();
            return;
        }
        if TABLE_DIVIDER.is_match(&line) {
            return;
        }
        let kind = LineKind::of(&line);
        if kind != LineKind::Text || self.stands_alone {
            self.end_segment();
        }
        self.lines.push(kind.without_marker(&line));
        self.stands_alone = matches!(kind, LineKind::Heading | LineKind::Table);
    }

    fn end_segment(&mut self) {
        if !self.lines.is_empty() {
            self.segments.push(self.lines.join(" "));
        }
        self.lines.clear();
        self.stands_alone = false;
    }

    fn end_paragraph(&mut self) {
        self.end_segment();
        if !self.segments.is_empty() {
            self.paragraphs.push(std::mem::take(&mut self.segments));
        }
    }
}

/// A line of three or more dashes, stars, underscores or equal signs.
fn is_ruler(line: &str) -> bool {
    let mut signs = line.chars().filter(|sign| !is_space(*sign));
    let are_marks = signs
        .clone()
        .all(|sign| matches!(sign, '-' | '*' | '_' | '='));
    are_marks && signs.nth(2).is_some()
}

fn sentences(segment: &str) -> Vec<Sentence> {
    let is_gap = |sign| is_space(sign) || matches!(sign, '*' | '_' | '`' | '~' | '|');
    let words: Vec<&str> = segment
        .split(is_gap)
        .filter(|word| !word.is_empty())
        .collect();
    let sentences = split(&words.join(" ")).into_iter().map(|text| Sentence {
        word_count: WORD.find_iter(&text).count(),
        text,
    });
    sentences
        .filter(|sentence| sentence.word_count > 0)
        .collect()
}

fn split(text: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut start = 0;
    for end in SENTENCE_END.find_iter(text) {
        if ends_sentence(text, end) {
            sentences.push(trim(&text[start..end.end()]).to_owned());
            start = end.end();
        }
    }
    sentences.push(trim(&text[start..]).to_owned());
    sentences
}

fn ends_sentence(text: &str, end: Match<'_>) -> bool {
    let after = &text[end.end()..];
    if !(after.is_empty() || after.starts_with(is_space)) {
        return false;
    }
    let punctuation = end.as_str();
    if punctuation.contains(['!', '?']) || punctuation.starts_with("..") {
        return true;
    }
    let before = &text[..end.start()];
    let word = before.rsplit(is_space).next().unwrap_or_default();
    let word = word
        .trim_start_matches(['(', '"', '\'', '“', '‘', '['])
        .to_lowercase();
    // A character of two units counted as none of the letters or digits looked for here.
    let next = after.trim_start_matches(is_space).chars().next();
    let next = next.filter(|next| next.len_utf16() == 1);
    !is_abbreviation(&word, next)
}

fn is_abbreviation(word: &str, next: Option<char>) -> bool {
    let is_single_letter = || word.chars().nth(1).is_none() && INITIALS.is_match(word);
    if is_single_letter() || WITHIN_A_SENTENCE.contains(&word) {
        return true;
    }
    if BEFORE_A_CAPITAL.contains(&word) {
        return !next.is_some_and(is_capital);
    }
    if INITIALS.is_match(word) {
        return true;
    }
    BEFORE_A_NUMBER.contains(&word) && next.is_some_and(char::is_numeric)
}

fn is_capital(sign: char) -> bool {
    let has_case = !sign.to_uppercase().eq(sign.to_lowercase());
    has_case && sign.to_uppercase().eq([sign])
}
