// SPDX-License-Identifier: Apache-2.0
//! The text the crate gets to read, which can hold more than the text of the article.

use std::ops::Range;

use super::marks::Mark;
use super::source::{Source, line_at};

/// The text as the crate got it. The places in the tree refer to it.
#[derive(Default)]
pub(super) struct GivenText {
    pub(super) text: String,
    /// The bytes at which a character was added, in the order of the text.
    added: Vec<usize>,
}

impl GivenText {
    pub(super) fn new(text: String) -> Self {
        let added = Vec::new();
        Self { text, added }
    }

    /// Puts a part of another one behind this one.
    pub(super) fn push(&mut self, other: &Self, part: Range<usize>) {
        let end = self.text.len();
        let first = other.added.partition_point(|at| *at < part.start);
        let marks = other.added[first..].iter();
        let marks = marks.take_while(|at| **at < part.end);
        self.added.extend(marks.map(|at| at - part.start + end));
        self.text.push_str(&other.text[part]);
    }

    /// Puts a line into this text that the original does not hold.
    pub(super) fn add_line(&mut self, at: usize, line: &str) {
        let width = line.len() + 1;
        let first = self.added.partition_point(|place| *place < at);
        for place in &mut self.added[first..] {
            *place += width;
        }
        self.added.splice(first..first, at..at + width);
        self.text.insert(at, '\n');
        self.text.insert_str(at, line);
    }

    /// The text with more marks, which come in its order.
    pub(super) fn with_marks(&self, marks: &[Mark]) -> Self {
        let mut text = String::with_capacity(self.text.len() + marks.len() * 3);
        let mut added = Vec::with_capacity(self.added.len() + marks.len());
        let mut earlier = self.added.iter().peekable();
        let mut done = 0;
        for &(at, mark) in marks {
            while let Some(place) = earlier.next_if(|place| **place < at) {
                added.push(place - done + text.len());
            }
            text.push_str(&self.text[done..at]);
            done = at;
            added.push(text.len());
            text.push(mark);
        }
        added.extend(earlier.map(|place| place - done + text.len()));
        text.push_str(&self.text[done..]);
        Self { text, added }
    }

    /// Puts a mark behind this text.
    pub(super) fn add(&mut self, mark: char) {
        self.added.push(self.text.len());
        self.text.push(mark);
    }

    pub(super) fn is_added(&self, place: usize) -> bool {
        self.added.binary_search(&place).is_ok()
    }

    /// Whether a line that starts here was added as a whole.
    pub(super) fn is_added_line(&self, start: usize, line: &str) -> bool {
        self.is_added(start) && self.is_added(start + line.len())
    }

    /// Where the line starts that ends at this byte, when it is one that was added.
    pub(super) fn added_line(&self, end: usize) -> Option<usize> {
        // Nearly no place is one, and the way back to the start of a line can be long.
        let last = end.checked_sub(1)?;
        if !self.is_added(last) {
            return None;
        }
        let start = Source::new(&self.text).line_start(end);
        let first = self.added.binary_search(&start).ok()?;
        let place = self.added.get(first + (end - start).checked_sub(1)?)?;
        (*place == last).then_some(start)
    }

    /// The lines of the text, and whether each one was added.
    pub(super) fn lines(&self) -> impl Iterator<Item = (&str, bool)> {
        let mut rest = self.text.as_str();
        std::iter::from_fn(move || {
            let start = self.text.len() - rest.len();
            let (line, _, after) = line_at(rest);
            let has_line = !rest.is_empty();
            rest = after;
            has_line.then(|| (line, self.is_added_line(start, line)))
        })
    }

    /// What was found out about each byte of this text, for the bytes of the original. A text with stand-ins has others.
    pub(super) fn of_original<T: Clone>(&self, bytes: &[T]) -> Vec<T> {
        let mut original = Vec::with_capacity(bytes.len());
        let mut done = 0;
        for &at in &self.added {
            original.extend_from_slice(&bytes[done..at]);
            let mark = self.text[at..].chars().next();
            done = at + mark.map_or(0, char::len_utf8);
        }
        original.extend_from_slice(&bytes[done..]);
        original
    }

    /// The place in the original text that stands for one in this one.
    pub(super) fn original_place(&self, original: &str, place: usize) -> usize {
        let marks = self.added.iter().filter(|at| **at < place).count();
        // Every other character stands for one of the original, though one may be longer than the other.
        let before = self.text.get(..place).unwrap_or(&self.text);
        let characters = before.chars().count() - marks;
        let mut places = original.char_indices();
        places.nth(characters).map_or(original.len(), |(at, _)| at)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::GivenText;

    /// The longest line an article can have. Going back to its start for each place would take minutes.
    #[test]
    fn an_added_line_is_found_soon_behind_a_long_one() {
        let line = "a ".repeat(100_000);
        let mut given = GivenText::new(format!("{line}\n"));
        let start = given.text.len();
        given.add_line(start, "```");
        let asked = Instant::now();
        assert!((0..=line.len()).all(|end| given.added_line(end).is_none()));
        assert_eq!(given.added_line(start + 3), Some(start));
        assert!(asked.elapsed() < Duration::from_secs(10));
    }
}
