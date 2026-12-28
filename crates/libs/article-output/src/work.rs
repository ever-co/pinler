// SPDX-License-Identifier: Apache-2.0
//! How much work a text is, and the refusal of one that is too much.
//!
//! The time to read a text grows with the square of the marks in one paragraph. An article has room for so many of them
//! on one line that the server would work for minutes. So the work of each reading is estimated before it is done, and a
//! text that needs more than an article ever should is refused. The estimate holds no clock: the same article gets the
//! same answer on every server.

use std::cell::Cell;

use crate::markdown::{Cost, cost};

/// The work one result may take, in the unit of [`Cost`]. It stands for about one second.
const MOST_WORK: u64 = 1_500_000_000;

/// Why an article is refused, in the words the person reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TooLongError {
    /// One line is a paragraph with too much in it.
    #[error(
        "Line {line} is too long for the formatting in it. Break it into shorter paragraphs with an empty line between \
         them."
    )]
    Line {
        /// Which line of the text, from 1.
        line: usize,
    },
    /// Lines without an empty one between them hold too much together.
    #[error(
        "Lines {first} to {last} are too much for one paragraph, list or table. Break them into smaller ones with an \
         empty line between them."
    )]
    Lines {
        /// The first of them, from 1.
        first: usize,
        /// The last of them.
        last: usize,
    },
    /// The text has too many lines.
    #[error("This article has {lines} lines, which is too many. Split it into several articles.")]
    Article {
        /// How many it has.
        lines: usize,
    },
}

/// Counts the work of all readings one result needs.
pub(crate) struct Work {
    left: Cell<Option<u64>>,
}

impl Work {
    pub(crate) fn new() -> Self {
        let left = Cell::new(Some(MOST_WORK));
        Self { left }
    }

    /// Whether a text may still be read. Once one may not, no other one may either.
    pub(crate) fn allows(&self, text: &str) -> bool {
        let left = self.left.get();
        let left = left.and_then(|left| left.checked_sub(cost(text).whole()));
        self.left.set(left);
        left.is_some()
    }

    /// The result, unless something was left unread on the way to it.
    pub(crate) fn checked<T>(&self, result: T, markdown: &str) -> Result<T, TooLongError> {
        match self.left.get() {
            Some(_) => Ok(result),
            None => Err(refusal(&cost(markdown))),
        }
    }
}

/// Names what costs most.
fn refusal(cost: &Cost) -> TooLongError {
    let heaviest = &cost.heaviest;
    if cost.of_lines() > heaviest.cost {
        return TooLongError::Article { lines: cost.lines };
    }
    if heaviest.first == heaviest.last {
        return TooLongError::Line {
            line: heaviest.first,
        };
    }
    TooLongError::Lines {
        first: heaviest.first,
        last: heaviest.last,
    }
}
