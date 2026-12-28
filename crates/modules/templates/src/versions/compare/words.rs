// SPDX-License-Identifier: Apache-2.0
//! The words of a line, and which of them stayed.

use std::collections::BTreeMap;

use ever_pinler_templates_api::Style;

/// How many pairs of words are compared for one text. After that a place that changed is told as a whole.
const MOST_PAIRS: usize = 4_000_000;

/// How many pairs may still be compared.
#[derive(Debug)]
pub(super) struct Budget(usize);

impl Budget {
    /// Whether that many may be compared, which are then taken off.
    pub(super) fn take(&mut self, pairs: usize) -> bool {
        let left = self.0.checked_sub(pairs);
        self.0 = left.unwrap_or(self.0);
        left.is_some()
    }
}

impl Default for Budget {
    fn default() -> Self {
        Self(MOST_PAIRS)
    }
}

/// Whether some words stayed, went or came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Told {
    Same,
    Removed,
    Added,
}

/// Words that follow each other and have one fate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stretch {
    pub(crate) told: Told,
    pub(crate) text: String,
}

/// A word, a space, a sign or a whole field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Token {
    text: String,
    look: Look,
}

/// How a word looks. Where its link leads is told by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Look {
    bold: bool,
    italic: bool,
    is_link: bool,
}

/// What became of the words of a line.
#[derive(Debug, Default)]
pub(super) struct Line {
    pub(super) words: Vec<Stretch>,
    /// Whether words that stayed look different now.
    pub(super) looks_different: bool,
}

impl Token {
    pub(super) fn new(text: &str, style: &Style) -> Self {
        let look = Look {
            bold: style.bold,
            italic: style.italic,
            is_link: style.link.is_some(),
        };
        Self {
            text: text.to_owned(),
            look,
        }
    }

    /// Takes in more letters of the same word, which look different, or answers `false` when they begin another one.
    pub(super) fn takes_in(&mut self, part: &str, style: &Style) -> bool {
        let sorts = (self.text.chars().last(), part.chars().next());
        let (Some(last), Some(first)) = sorts else {
            return false;
        };
        let goes_on = Sort::of(last) == Sort::of(first) && Sort::of(last) != Sort::Sign;
        if goes_on {
            self.text.push_str(part);
            self.look.bold |= style.bold;
            self.look.italic |= style.italic;
            self.look.is_link |= style.link.is_some();
        }
        goes_on
    }

    fn is_space(&self) -> bool {
        self.text.chars().all(char::is_whitespace)
    }
}

/// What a letter belongs to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Word,
    Space,
    /// A sign stands by itself.
    Sign,
}

impl Sort {
    fn of(letter: char) -> Self {
        if letter.is_alphanumeric() || letter == '_' {
            Self::Word
        } else if letter.is_whitespace() {
            Self::Space
        } else {
            Self::Sign
        }
    }
}

/// Cuts written words into words, spaces and signs.
pub(super) fn cut(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut before = None;
    for (at, letter) in text.char_indices() {
        let now = Sort::of(letter);
        if before.is_some_and(|before| before != now || now == Sort::Sign) {
            parts.push(&text[start..at]);
            start = at;
        }
        before = Some(now);
    }
    if start < text.len() {
        parts.push(&text[start..]);
    }
    parts
}

/// How many words two lines share, spaces not counted.
pub(super) fn shared(one: &[Token], other: &[Token]) -> usize {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for token in one.iter().filter(|token| !token.is_space()) {
        *counts.entry(token.text.as_str()).or_default() += 1;
    }
    let mut shared = 0;
    for token in other.iter().filter(|token| !token.is_space()) {
        if let Some(left) = counts
            .get_mut(token.text.as_str())
            .filter(|left| **left > 0)
        {
            *left -= 1;
            shared += 1;
        }
    }
    shared
}

pub(super) fn count(tokens: &[Token]) -> usize {
    tokens.iter().filter(|token| !token.is_space()).count()
}

/// Which words stayed, went and came, in the order they are read.
pub(super) fn told(before: &[Token], after: &[Token], budget: &mut Budget) -> Line {
    let stayed = stayed(before, after, budget, |one, other| one.text == other.text);
    let mut looks = stayed
        .iter()
        .map(|(one, other)| (before[*one].look, after[*other].look));
    let looks_different = looks.any(|(one, other)| one != other);
    let mut fates: Vec<(Told, &Token)> = Vec::new();
    let (mut from, mut to) = (0, 0);
    let end = (before.len(), after.len());
    for (next_old, next_new) in stayed.into_iter().chain([end]) {
        let went = before[from..next_old].iter();
        fates.extend(went.map(|token| (Told::Removed, token)));
        let came = after[to..next_new].iter();
        fates.extend(came.map(|token| (Told::Added, token)));
        fates.extend(after.get(next_new).map(|token| (Told::Same, token)));
        (from, to) = (next_old + 1, next_new + 1);
    }
    Line {
        words: stretches(&fates),
        looks_different,
    }
}

/// A line whose words all have one fate.
pub(super) fn whole(tokens: &[Token], told: Told) -> Vec<Stretch> {
    let fates: Vec<(Told, &Token)> = tokens.iter().map(|token| (told, token)).collect();
    stretches(&fates)
}

/// Joins what follows each other. A single space between two changed words belongs to the change, because a line that
/// changes back and forth at every word reads badly.
fn stretches(fates: &[(Told, &Token)]) -> Vec<Stretch> {
    let mut told: Vec<Stretch> = Vec::new();
    let mut change = (String::new(), String::new());
    let mut spaces = String::new();
    for (fate, token) in fates {
        let is_changing = !change.0.is_empty() || !change.1.is_empty();
        match fate {
            Told::Same if is_changing && token.is_space() => spaces.push_str(&token.text),
            Told::Same => {
                flush(&mut told, &mut change);
                let text = std::mem::take(&mut spaces) + &token.text;
                push(&mut told, Told::Same, &text);
            }
            Told::Removed | Told::Added => {
                change.0.push_str(&spaces);
                change.1.push_str(&spaces);
                spaces.clear();
                let side = if *fate == Told::Removed {
                    &mut change.0
                } else {
                    &mut change.1
                };
                side.push_str(&token.text);
            }
        }
    }
    flush(&mut told, &mut change);
    push(&mut told, Told::Same, &spaces);
    told
}

fn flush(told: &mut Vec<Stretch>, change: &mut (String, String)) {
    push(told, Told::Removed, &std::mem::take(&mut change.0));
    push(told, Told::Added, &std::mem::take(&mut change.1));
}

fn push(stretches: &mut Vec<Stretch>, told: Told, text: &str) {
    if text.is_empty() {
        return;
    }
    match stretches.last_mut() {
        Some(last) if last.told == told => last.text.push_str(text),
        _ => stretches.push(Stretch {
            told,
            text: text.to_owned(),
        }),
    }
}

/// The pairs that stand in the same order on both sides, by their places: what both begin and end with, and between that
/// the longest list there is, as far as the budget goes.
pub(super) fn stayed<A, B>(
    one: &[A],
    other: &[B],
    budget: &mut Budget,
    is_same: impl Fn(&A, &B) -> bool,
) -> Vec<(usize, usize)> {
    let same = |(one, other): &(&A, &B)| is_same(one, other);
    let head = one.iter().zip(other).take_while(same).count();
    let (old, new) = (&one[head..], &other[head..]);
    let tail = old.iter().rev().zip(new.iter().rev());
    let tail = tail.take_while(same).count();
    let (old, new) = (&old[..old.len() - tail], &new[..new.len() - tail]);

    let mut pairs: Vec<(usize, usize)> = (0..head).map(|at| (at, at)).collect();
    if budget.take(old.len().saturating_mul(new.len())) {
        let between = longest_common(old, new, &is_same).into_iter();
        pairs.extend(between.map(|(one, other)| (head + one, head + other)));
    }
    let ends = (one.len() - tail, other.len() - tail);
    pairs.extend((0..tail).map(|at| (ends.0 + at, ends.1 + at)));
    pairs
}

/// The longest list of pairs that stand in the same order on both sides, by their places. Of several equally long ones
/// it takes the first in the older list.
pub(super) fn longest_common<A, B>(
    one: &[A],
    other: &[B],
    is_same: impl Fn(&A, &B) -> bool,
) -> Vec<(usize, usize)> {
    let width = other.len() + 1;
    let mut lengths = vec![0_u32; (one.len() + 1) * width];
    for row in (0..one.len()).rev() {
        for column in (0..other.len()).rev() {
            let at = row * width + column;
            lengths[at] = if is_same(&one[row], &other[column]) {
                lengths[at + width + 1] + 1
            } else {
                lengths[at + width].max(lengths[at + 1])
            };
        }
    }
    let mut pairs = Vec::new();
    let (mut row, mut column) = (0, 0);
    while row < one.len() && column < other.len() {
        let at = row * width + column;
        if is_same(&one[row], &other[column]) {
            pairs.push((row, column));
            row += 1;
            column += 1;
        } else if lengths[at + width] >= lengths[at + 1] {
            row += 1;
        } else {
            column += 1;
        }
    }
    pairs
}
