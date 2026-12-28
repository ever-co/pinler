// SPDX-License-Identifier: Apache-2.0
//! Keeps the crate from the texts it cannot read.
//!
//! It stops at two forms, and both can stand in an article:
//!
//! - Code without a closing fence in a list, with an item of another kind behind it. See [`Fence`].
//! - A line of `=` or `-` right below a heading or a definition, with another heading right behind it that is marked by
//!   such a line. A mark in the first line makes it what it is: a line across the page when it holds three dashes or
//!   more, and text otherwise.

use markdown::mdast::Node;

use super::columns::indent;
use super::fences::{Fence, open_code, starts_item};
use super::given::GivenText;
use super::marks::{Mark, tabs_in_marker};
use super::place::{Place, last_block};
use super::reading::{Reader, take_apart};
use super::source::{Source, end_of, line_at, line_ending, start_of};

/// How many bytes are read to find out what the end of a text is. No article comes near it.
const MAX_BYTES: usize = 2_000_000;
/// The lowest number of dashes in a line across the page.
const LINE_ACROSS: usize = 3;

/// A text that is made ready line by line.
struct Preparing<'a> {
    /// The text as far as it was read.
    given: GivenText,
    /// Where the last block starts that stands directly in it.
    last_block: usize,
    /// How many bytes may still be read.
    bytes: usize,
    reader: &'a Reader<'a>,
    space: Option<char>,
}

/// The text with what it needs to be read. Lines that were added to it before are set anew.
pub(super) fn prepared(given: &GivenText, reader: &Reader<'_>, space: Option<char>) -> GivenText {
    let mut ready = Preparing {
        given: GivenText::default(),
        last_block: 0,
        bytes: MAX_BYTES,
        reader,
        space,
    };
    let mut fence: Option<Fence> = None;
    let mut line_above = "";
    let mut at = 0;
    while at < given.text.len() {
        let (line, ending, _) = line_at(&given.text[at..]);
        let start = at;
        at += line.len() + ending.len();
        if given.is_added_line(start, line) {
            continue;
        }
        let mut closes = false;
        if let Some(open) = fence {
            closes = open.is_closed_by(line, &reader.options);
            fence = if closes {
                None
            } else {
                ready.still_open(open, line)
            };
        } else if let Some(mark) = ready.mark_in_underline(line_above, line) {
            let marked = start + mark.0;
            ready.given.push(given, start..marked);
            ready.given.add(mark.1);
            ready.given.push(given, marked..at);
            line_above = line;
            continue;
        }
        if fence.is_none() && !closes {
            fence = Fence::opened_by(line, &reader.options);
        }
        ready.given.push(given, start..at);
        line_above = line;
    }
    ready.given
}

impl Preparing<'_> {
    /// The fence when it is still open at this line.
    fn still_open(&mut self, fence: Fence, line: &str) -> Option<Fence> {
        if fence.may_end_at(line) {
            let start = self.last_block;
            let code = self.at_end(open_code)?;
            if indent(line) >= code.column {
                return Some(fence.in_column(code.column));
            }
            if starts_item(line) {
                self.given.add_line(start + code.end, &code.closing);
            }
            return None;
        }
        // When the first fence was no fence, this one can be.
        let is_fence = Fence::opened_by(line, &self.reader.options).is_none()
            || self.at_end(open_code).is_some();
        is_fence.then_some(fence)
    }

    /// The place in a line of `=` or `-` that needs a mark, and the mark.
    fn mark_in_underline(&mut self, above: &str, line: &str) -> Option<Mark> {
        let text = line.trim_start_matches([' ', '\t', '>']);
        let marks = text.trim_end_matches([' ', '\t']);
        let only = |mark: char| !marks.is_empty() && marks.chars().all(|one| one == mark);
        if above.trim().is_empty() || !(only('=') || only('-')) {
            return None;
        }
        let is_heading = self.at_end(heading_above)?;
        let at = line.len() - text.len();
        if only('-') && marks.len() >= LINE_ACROSS {
            return Some((at + 1, ' '));
        }
        // One dash below a heading is a list item without text.
        let is_item = is_heading && marks == "-";
        self.space.filter(|_| !is_item).map(|space| (at, space))
    }

    /// Reads the last block of the text so far. The spaces before the tabs in it stay only when something is found with
    /// them or without, because the text can still become something else.
    fn at_end<T>(&mut self, read: impl Fn(Source<'_>, &Place<'_>) -> Option<T>) -> Option<T> {
        let mut with_tabs: Option<GivenText> = None;
        let mut is_found = false;
        loop {
            let given = with_tabs.as_ref().unwrap_or(&self.given);
            let text = given.text.get(self.last_block..)?;
            self.bytes = self.bytes.checked_sub(text.len())?;
            let source = Source::new(text);
            let root = self.reader.tree_of(text)?;
            let place = last_block(source, &root, usize::MAX);
            let items = place.around.iter();
            let tabs = items.flat_map(|(block, _)| tabs_in_marker(source, block));
            let tabs: Vec<Mark> = tabs
                .map(|(at, mark)| (self.last_block + at, mark))
                .collect();
            let found = read(source, &place);
            is_found |= found.is_some();
            if tabs.is_empty() {
                self.last_block += start_of_last(source, &root);
                take_apart(root);
                if let Some(given) = with_tabs.filter(|_| is_found) {
                    self.given = given;
                }
                return found;
            }
            take_apart(root);
            with_tabs = Some(given.with_marks(&tabs));
        }
    }
}

/// Whether the block right above the next line is a heading with a line under it. None when it is no definition either.
fn heading_above(source: Source<'_>, place: &Place<'_>) -> Option<bool> {
    let behind = source.from(end_of(place.block).offset);
    let is_above = line_ending(behind) == Some(behind);
    let is_underlined = !source.of(place.block).trim_start().starts_with('#');
    match place.block {
        Node::Heading(_) if is_above && is_underlined => Some(true),
        Node::Definition(_) if is_above => Some(false),
        _ => None,
    }
}

/// Where the line starts of the last block that stands directly in the text, or of the last item when it is a list.
fn start_of_last(source: Source<'_>, root: &Node) -> usize {
    let mut last = root.children().and_then(|blocks| blocks.last());
    if let Some(Node::List(list)) = last {
        last = list.children.last();
    }
    last.map_or(0, |block| source.line_start(start_of(block).offset))
}
