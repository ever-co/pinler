// SPDX-License-Identifier: Apache-2.0
//! What the marks inside a paragraph cost, see [`super::cost`].

use std::collections::BTreeSet;

use super::cost::square;

/// A run of `*`, `_` or `~`. A longer one can be taken apart, two marks at a time.
const RUN: u64 = 5;
const SHORT_RUN: usize = 3;
/// The end of a link or a picture.
const LINK: u64 = 10;
/// What is looked at once and stays text or becomes one thing.
const SMALL: u64 = 2;
/// An opening without its end is looked for in the whole paragraph. This is the cost of each byte.
const SEARCH: u64 = 100;

/// The marks of a paragraph, a heading or a row.
#[derive(Default)]
pub(super) struct Inline {
    pub(super) changes: u64,
    bytes: u64,
    /// The openings that can be without their end.
    openings: u64,
    /// The lengths of the runs of backticks. Every run of a length but the last has its end.
    ticks: BTreeSet<usize>,
}

impl Inline {
    pub(super) fn of(text: &str) -> Self {
        let mut inline = Self::default();
        inline.add(text);
        inline
    }

    pub(super) fn cost(&self) -> u64 {
        let lengths = u64::try_from(self.ticks.len()).unwrap_or(u64::MAX);
        let searches = self.openings.saturating_add(lengths);
        let search = searches.saturating_mul(self.bytes).saturating_mul(SEARCH);
        square(self.changes).saturating_add(search)
    }

    /// Adds a line.
    pub(super) fn add(&mut self, text: &str) {
        self.bytes += u64::try_from(text.len()).unwrap_or(u64::MAX);
        let mut in_link = false;
        let mut rest = text.as_bytes();
        while let [one, behind @ ..] = rest {
            let mut length = 1;
            self.changes += match one {
                b'*' | b'_' | b'~' => {
                    length = run(rest);
                    let more = u64::try_from(length.saturating_sub(SHORT_RUN)).unwrap_or(u64::MAX);
                    RUN.saturating_mul(more.saturating_add(1))
                }
                b'`' => {
                    length = run(rest);
                    self.ticks.insert(length);
                    SMALL
                }
                b'\\' => {
                    length = 2;
                    1
                }
                b']' => {
                    in_link = behind.starts_with(b"(");
                    length += usize::from(in_link);
                    LINK
                }
                // A title in brackets can go on to the end of the paragraph, and so can a comment.
                b'(' if in_link => {
                    in_link = false;
                    self.openings += 1;
                    1
                }
                b')' => {
                    in_link = false;
                    0
                }
                b'<' => {
                    self.openings +=
                        u64::from(behind.starts_with(b"!") || behind.starts_with(b"?"));
                    SMALL
                }
                b'[' | b'@' | b'&' => SMALL,
                b'!' | b'.' | b':' | b'|' => 1,
                _ => 0,
            };
            rest = rest.get(length..).unwrap_or_default();
        }
    }
}

/// How often the first byte stands there in a row.
fn run(text: &[u8]) -> usize {
    text.iter()
        .take_while(|byte| text.first() == Some(byte))
        .count()
}
