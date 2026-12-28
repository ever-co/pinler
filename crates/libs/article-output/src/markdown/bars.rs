// SPDX-License-Identifier: Apache-2.0
//! Bars at the ends of lines that are no part of the next table.
//!
//! The crate counts a line that ends with `|` in with the head of the next table when the line behind it leaves the
//! list item or the quote, or starts one.

use markdown::mdast::Node;

use super::columns::is_lazy;
use super::source::{Source, end_of, line_at, start_of};
use super::steps::holds_blocks;

const BLANKS: [char; 2] = [' ', '\t'];

/// The bars in a text that need a mark behind them.
#[derive(Default)]
pub(super) struct Bars {
    pub(super) places: Vec<usize>,
    /// Whether the text could be a table. It will be read again when something before it is missing.
    pub(super) like_table: bool,
}

impl Bars {
    /// Those of a paragraph.
    pub(super) fn of(
        source: Source<'_>,
        parent: &Node,
        paragraph: &Node,
        next: Option<&Node>,
    ) -> Self {
        let mut bars = Self::default();
        let end = end_of(paragraph).offset;
        let mut at = start_of(paragraph).offset;
        while let Some((_, next_line)) = source.next_line_ending(at)
            && next_line < end
        {
            let is_text = bars.add(source, at, || leaves(source, parent, next_line));
            // The lines from a tag on will be read again.
            let next = source.from(next_line).trim_start_matches(BLANKS);
            if is_text && next.starts_with('<') {
                return bars;
            }
            at = next_line;
        }
        let is_last = holds_blocks(parent) || next.is_some_and(holds_blocks);
        bars.add(source, at, || is_last);
        bars
    }

    /// Looks at the line that starts at this byte. True when it ends with a bar that needs a mark.
    fn add(&mut self, source: Source<'_>, at: usize, ends_text: impl Fn() -> bool) -> bool {
        let (line, _, _) = line_at(source.from(at));
        self.like_table |= is_table_rule(line);
        let text = line.trim_end_matches(BLANKS);
        let needs_mark = text.ends_with('|') && ends_text();
        if needs_mark {
            self.places.push(at + text.len());
        }
        needs_mark
    }
}

/// Whether the line that starts at this byte stands outside a list item or a quote. An item goes on over empty lines.
fn leaves(source: Source<'_>, container: &Node, line_start: usize) -> bool {
    let (line, _, _) = line_at(source.from(line_start));
    let text = line.trim_start_matches(BLANKS);
    match container {
        Node::ListItem(_) => !text.is_empty() && is_lazy(source, container, line_start),
        Node::Blockquote(_) => !text.starts_with('>'),
        _ => false,
    }
}

/// Whether a line holds only what stands below the head of a table.
fn is_table_rule(line: &str) -> bool {
    let line = line.trim_start_matches([' ', '\t', '>']);
    let only_rule = line.chars().all(|one| "|-: \t".contains(one));
    only_rule && line.contains('-') && line.contains('|')
}
