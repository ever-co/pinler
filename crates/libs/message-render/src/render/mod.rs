// SPDX-License-Identifier: Apache-2.0
//! What one person reads, as a page and as plain text. Both say the same and lead to the same links.

mod html;
mod look;
mod text;

use std::collections::BTreeMap;

use ever_pinler_templates_api::{GoesTo, NumberedLink, Part};

use crate::filled::FilledBlock;

pub(crate) use html::{Page, put_together};
pub(crate) use look::Look;
pub(crate) use text::plain_text;

/// The links of a message. One address has one number, however often it is there.
#[derive(Debug, Default)]
pub(crate) struct Links {
    numbers: BTreeMap<(u8, String), u16>,
    links: Vec<NumberedLink>,
}

impl Links {
    /// The number of a link, from 1. When there are too many it is 0, which no message may hold.
    fn number(&mut self, goes_to: &GoesTo) -> u16 {
        let key = match goes_to {
            GoesTo::Page {
                address,
                holds_a_value,
            } => (u8::from(*holds_a_value), address.clone()),
            GoesTo::LetsIn { address } => (2, address.clone()),
            GoesTo::WayOut => (3, String::new()),
        };
        if let Some(number) = self.numbers.get(&key) {
            return *number;
        }
        let goes_to = goes_to.clone();
        self.links.push(NumberedLink { goes_to });
        let number = u16::try_from(self.links.len()).unwrap_or(0);
        self.numbers.insert(key, number);
        number
    }

    /// All of them, in the order of their numbers.
    pub(crate) fn all(self) -> Vec<NumberedLink> {
        self.links
    }
}

/// Whether a text ends with a line across, so that the footer needs none of its own.
fn ends_with_a_line(blocks: &[FilledBlock]) -> bool {
    matches!(blocks.last(), Some(FilledBlock::Line))
}

/// Words that are ready, with the number of a link between them wherever an address is put in later.
#[derive(Debug, Default)]
struct Parts {
    done: Vec<Part>,
    ready: String,
}

impl Parts {
    fn put(&mut self, words: &str) {
        self.ready.push_str(words);
    }

    fn link(&mut self, number: u16) {
        if !self.ready.is_empty() {
            self.done.push(Part::Ready(std::mem::take(&mut self.ready)));
        }
        self.done.push(Part::Link(number));
    }

    fn all(mut self) -> Vec<Part> {
        if !self.ready.is_empty() {
            self.done.push(Part::Ready(self.ready));
        }
        self.done
    }
}
