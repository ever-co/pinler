// SPDX-License-Identifier: Apache-2.0
//! The own words of an answer, its signature and the mail it quotes.

use std::ops::Range;

use crate::heads::{Head, first_head};

/// The parts of an answer. Together they are the whole text, apart from the space between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parts<'a> {
    /// What the person wrote. The whole text, when it is not certain where that ends.
    pub own: &'a str,
    /// The signature with the `--` above it, or nothing.
    pub signature: &'a str,
    /// The quoted mail with the line above it, or nothing.
    pub quote: &'a str,
}

impl<'a> Parts<'a> {
    /// Takes an answer apart. Where two signs contradict each other, such as words of the person between the lines of
    /// the quoted mail, nothing is cut.
    pub fn of(text: &'a str) -> Self {
        let whole = Self {
            own: text.trim(),
            signature: "",
            quote: "",
        };
        cut(text)
            .filter(|parts| !parts.own.is_empty())
            .unwrap_or(whole)
    }
}

fn cut(text: &str) -> Option<Parts<'_>> {
    let lines = Lines::of(text);
    let quote = quote(&lines.all)?;
    let (before, after) = (0..quote.start, quote.end..lines.all.len());
    let mut own = before.clone();
    let mut signature = 0..0;
    if lines.first(after.clone()).is_some_and(is_mark) && lines.first(before.clone()).is_some() {
        // The signature stands below the quoted mail.
        signature = after;
    } else if lines.first(before.clone()).is_none() {
        own = after;
    } else if lines.first(after).is_some() {
        return None;
    }
    let mut marks = own
        .clone()
        .filter(|line| lines.all.get(*line).is_some_and(|line| is_mark(line)));
    if let Some(mark) = marks.next() {
        if marks.next().is_some() || !signature.is_empty() {
            return None;
        }
        signature = mark..own.end;
        own.end = mark;
    }
    Some(Parts {
        own: lines.text(own),
        signature: lines.text(signature),
        quote: lines.text(quote),
    })
}

/// The lines of the quoted mail, none when there is none. Nothing when it is not certain which they are.
fn quote(lines: &[&str]) -> Option<Range<usize>> {
    let is_quoted = |line: &&str| line.trim_start().starts_with('>');
    let marked = lines.iter().position(is_quoted);
    let last = lines.iter().rposition(is_quoted).map_or(0, |last| last + 1);
    // All lines with a mark belong together, with nothing but empty lines between them.
    let run = |from: usize| {
        let mut inside = lines.get(from..last)?.iter();
        inside
            .all(|line| is_quoted(line) || line.trim().is_empty())
            .then_some(last)
    };
    let end = lines.len();
    let without_head = || marked.map_or(Some(end..end), |first| Some(first..run(first)?));
    let head = first_head(lines);
    let first = match head {
        None => return without_head(),
        Some(Head::Sentence { first, .. } | Head::Labels { first }) => first,
    };
    if marked.is_some_and(|marked| marked < first) {
        return None;
    }
    let Some(Head::Sentence {
        end: below,
        is_certain,
        ..
    }) = head
    else {
        return Some(first..end);
    };
    let next = lines
        .iter()
        .skip(below)
        .find(|line| !line.trim().is_empty());
    if next.is_some_and(is_quoted) {
        return Some(first..run(below)?);
    }
    if is_certain {
        Some(first..end)
    } else {
        without_head()
    }
}

/// The line that mail programs put above a signature.
fn is_mark(line: &str) -> bool {
    line.trim_end() == "--"
}

struct Lines<'a> {
    text: &'a str,
    all: Vec<&'a str>,
    /// Where each line begins, and at the end the length of the text.
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn of(text: &'a str) -> Self {
        let all: Vec<&str> = text.split_inclusive('\n').collect();
        let mut starts = vec![0];
        let mut length = 0;
        for line in &all {
            length += line.len();
            starts.push(length);
        }
        Self { text, all, starts }
    }

    /// The first line of these that is not empty.
    fn first(&self, range: Range<usize>) -> Option<&'a str> {
        let lines = self.all.get(range)?;
        lines.iter().copied().find(|line| !line.trim().is_empty())
    }

    fn text(&self, range: Range<usize>) -> &'a str {
        let place = |line: usize| self.starts.get(line).copied().unwrap_or(self.text.len());
        let text = self.text.get(place(range.start)..place(range.end));
        text.unwrap_or_default().trim()
    }
}
