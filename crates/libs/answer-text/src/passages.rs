// SPDX-License-Identifier: Apache-2.0
//! The candidates of an answer: where each tracked company may be named, and the passage around each place.
//!
//! A passage is the sentence of the find and the sentences after it, at most [`MOST_SENTENCES`]. It stops before a
//! heading, a row of a table, or a sentence where another tracked company is found. A find in a heading or a row is a
//! passage of that heading or row alone. Sentences end at `.`, `!`, `?` or `…` before a space, at the full stops of
//! Chinese and Japanese, at a space between two Thai words, and at the end of a line.

use std::cmp::Reverse;

use crate::clean::{Cleaned, LineKind, clean};
use crate::finds::{Find, domain_finds, name_finds};

/// The most sentences in one passage.
pub const MOST_SENTENCES: usize = 3;

/// The version of the way answers are cleaned, names found and passages cut. A judge keeps it in its own version,
/// since a change here can change a verdict.
pub const VERSION: &str = "answer-text-1";

/// A tracked company as the answer is searched for it.
#[derive(Debug, Clone, Copy)]
pub struct Tracked<'a> {
    /// Its name and other names.
    pub names: &'a [String],
    /// Its domains.
    pub domains: &'a [String],
}

/// A range of the stored answer, in characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Span {
    /// The first character.
    pub start: usize,
    /// After the last character.
    pub end: usize,
}

/// A passage that may name a company.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    /// Where it stands in the stored answer.
    pub span: Span,
    /// Its words, cleaned for reading, on one line.
    pub text: String,
}

/// What the answer holds of one tracked company.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Candidates {
    /// Each place a name or a domain stands, in the stored answer, in order.
    pub finds: Vec<Span>,
    /// The passages around them, in order, each once.
    pub passages: Vec<Passage>,
}

/// A sentence of the cleaned text.
#[derive(Debug, Clone, Copy)]
struct Sentence {
    start: usize,
    end: usize,
    kind: LineKind,
}

/// Whether the character ends a sentence wherever it stands.
fn closes_anywhere(character: char) -> bool {
    matches!(character, '。' | '！' | '？' | '｡')
}

/// Whether a space between these two characters ends a sentence: the space between two Thai words does.
fn thai_space(before: Option<&char>, after: Option<&char>) -> bool {
    let thai = |character: Option<&char>| {
        character.is_some_and(|one| ('\u{0E00}'..='\u{0E7F}').contains(one))
    };
    thai(before) && thai(after)
}

/// The sentences of the cleaned text, line by line.
fn sentences(cleaned: &Cleaned) -> Vec<Sentence> {
    let chars = cleaned.chars();
    let mut found = Vec::new();
    for line in cleaned.lines() {
        let whole = matches!(line.kind, LineKind::Heading | LineKind::TableRow);
        let mut start = line.start;
        for place in line.start..line.end {
            let character = chars[place];
            let next = chars.get(place + 1).filter(|_| place + 1 < line.end);
            let ends = !whole
                && (closes_anywhere(character)
                    || (matches!(character, '.' | '!' | '?' | '…')
                        && next.is_none_or(|one| *one == ' '))
                    || (character == ' '
                        && thai_space(place.checked_sub(1).and_then(|one| chars.get(one)), next)));
            if ends {
                let end = if character == ' ' { place } else { place + 1 };
                if end > start {
                    found.push(Sentence {
                        start,
                        end,
                        kind: line.kind,
                    });
                }
                start = place + 1;
            }
        }
        while start < line.end && chars[start] == ' ' {
            start += 1;
        }
        if start < line.end {
            found.push(Sentence {
                start,
                end: line.end,
                kind: line.kind,
            });
        }
    }
    for sentence in &mut found {
        while sentence.start < sentence.end && chars[sentence.start] == ' ' {
            sentence.start += 1;
        }
    }
    found
}

/// The finds of one company in the cleaned text, in order. A find inside another, such as `Acme` inside `Acme Booking`
/// or inside `acme.test`, counts once, as the longer one.
fn finds_of(cleaned: &Cleaned, company: &Tracked<'_>) -> Vec<Find> {
    let chars = cleaned.chars();
    let mut found: Vec<Find> = company
        .names
        .iter()
        .flat_map(|name| name_finds(chars, name))
        .chain(
            company
                .domains
                .iter()
                .flat_map(|domain| domain_finds(chars, domain)),
        )
        .collect();
    found.sort_by_key(|find| (find.start, Reverse(find.end)));
    let mut kept: Vec<Find> = Vec::with_capacity(found.len());
    for find in found {
        let inside = kept
            .last()
            .is_some_and(|last| last.start <= find.start && find.end <= last.end);
        if !inside {
            kept.push(find);
        }
    }
    kept
}

/// The sentence that holds a cleaned place.
fn sentence_of(sentences: &[Sentence], place: usize) -> Option<usize> {
    sentences
        .iter()
        .position(|sentence| sentence.start <= place && place < sentence.end)
}

/// The passage that opens at sentence `first` for a company whose sentences are `own`, with the sentences of the other
/// companies in `others`.
fn passage(sentences: &[Sentence], first: usize, others: &[bool]) -> (usize, usize) {
    let opening = sentences[first];
    if matches!(opening.kind, LineKind::Heading | LineKind::TableRow) {
        return (first, first);
    }
    let mut last = first;
    while last + 1 < sentences.len() && last + 1 - first < MOST_SENTENCES {
        let next = sentences[last + 1];
        let stops = matches!(next.kind, LineKind::Heading | LineKind::TableRow) || others[last + 1];
        if stops {
            break;
        }
        last += 1;
    }
    (first, last)
}

/// The candidates of every tracked company in a stored answer, in the order of the companies.
pub fn candidates(stored: &str, companies: &[Tracked<'_>]) -> Vec<Candidates> {
    let cleaned = clean(stored);
    let sentences = sentences(&cleaned);
    let finds: Vec<Vec<Find>> = companies
        .iter()
        .map(|company| finds_of(&cleaned, company))
        .collect();
    let holds: Vec<Vec<bool>> = finds
        .iter()
        .map(|own| {
            let mut held = vec![false; sentences.len()];
            for find in own {
                if let Some(at) = sentence_of(&sentences, find.start) {
                    held[at] = true;
                }
            }
            held
        })
        .collect();
    finds
        .iter()
        .enumerate()
        .map(|(company, own)| {
            let others: Vec<bool> = (0..sentences.len())
                .map(|at| {
                    holds
                        .iter()
                        .enumerate()
                        .any(|(other, held)| other != company && held[at])
                })
                .collect();
            let mut result = Candidates::default();
            for find in own {
                let (start, end) = cleaned.stored(find.start, find.end);
                result.finds.push(Span { start, end });
                let Some(at) = sentence_of(&sentences, find.start) else {
                    continue;
                };
                let (first, last) = passage(&sentences, at, &others);
                let (from, to) = (sentences[first].start, sentences[last].end);
                let (start, end) = cleaned.stored(from, to);
                let cut = Passage {
                    span: Span { start, end },
                    text: cleaned.slice(from, to),
                };
                if !result.passages.contains(&cut) {
                    result.passages.push(cut);
                }
            }
            result
        })
        .collect()
}
