// SPDX-License-Identifier: Apache-2.0
//! What it costs to read a text, estimated from its lines.
//!
//! The crate keeps the changes it makes to a paragraph or a table in a list, and goes through that list for each new
//! one. So the cost is the square of their number, and the marks here stand for them. The unit is about a nanosecond on
//! a busy computer. Every weight was measured with a text made of nothing else. Where a line can be read in two ways,
//! the dearer one counts.

use std::mem;

use markdown::ParseOptions;

use super::containers::Containers;
use super::fences::Fence;
use super::heads::{cells, is_rule};
use super::inline::Inline;
use super::source::line_at;

const LINE_IN_PARAGRAPH: u64 = 3;
const BAR: u64 = 6;
/// What a line adds to the changes of the text as a whole, and so does each item that starts behind another in it.
const LINE: u64 = 4;
/// The same for a line that is empty or code.
const PLAIN_LINE: u64 = 1;
/// Each line costs this much times the square of the quotes and list items it stands in.
const DEPTH: u64 = 1000;

/// The cost of a text.
#[derive(Default)]
pub(crate) struct Cost {
    /// How many lines the text has.
    pub(crate) lines: usize,
    /// The paragraph or table that costs most.
    pub(crate) heaviest: Part,
    /// The cost of all of them.
    parts: u64,
    /// The changes to the text as a whole that come with its lines.
    changes: u64,
    /// Those that come with items that start behind others in the same line.
    more_changes: u64,
}

/// Lines that are read together.
#[derive(Clone, Copy, Default)]
pub(crate) struct Part {
    pub(crate) first: usize,
    pub(crate) last: usize,
    pub(crate) cost: u64,
}

impl Cost {
    pub(crate) fn whole(&self) -> u64 {
        let changes = self.changes.saturating_add(self.more_changes);
        self.parts.saturating_add(square(changes))
    }

    /// What the number of lines costs.
    pub(crate) fn of_lines(&self) -> u64 {
        square(self.changes)
    }
}

pub(super) fn square(changes: u64) -> u64 {
    changes.saturating_mul(changes)
}

/// Estimates what it costs to read a text.
pub(crate) fn cost(markdown: &str) -> Cost {
    let options = ParseOptions::gfm();
    let mut reading = Lines::default();
    let mut rest = markdown;
    while !rest.is_empty() {
        let (line, _, after) = line_at(rest);
        reading.cost.lines += 1;
        reading.line(line, &options);
        rest = after;
    }
    reading.end_part();
    reading.cost
}

/// A text that is read line by line.
#[derive(Default)]
struct Lines<'a> {
    cost: Cost,
    containers: Containers,
    fence: Option<Fence>,
    part: Together<'a>,
}

/// What the lines hold that are read together.
#[derive(Default)]
struct Together<'a> {
    /// The first of them. Zero when there is none yet.
    first: usize,
    last: usize,
    inside: Inline,
    /// The cost of what a table costs only by its rows, and of the depth of the lines.
    more: u64,
    bars: u64,
    /// The depth of the table, when it is one.
    table: Option<(usize, usize)>,
    /// The last line, which can be the head of a table.
    above: &'a str,
}

impl<'a> Lines<'a> {
    fn line(&mut self, line: &'a str, options: &ParseOptions) {
        if self.is_in_code(line, options) {
            self.cost.changes += PLAIN_LINE;
            return;
        }
        if line.trim_start_matches([' ', '\t']).is_empty() {
            self.end_part();
            self.cost.changes += PLAIN_LINE;
            return;
        }
        self.cost.changes += LINE;
        let place = self.containers.enter(line);
        let items_behind = u64::try_from(place.new_items.saturating_sub(1)).unwrap_or(u64::MAX);
        self.cost.more_changes += LINE.saturating_mul(items_behind);
        if place.new_items > 0 {
            self.end_part();
        }
        if place.can_start_block {
            self.fence = Fence::opened_by(line, options);
        }
        let is_heading = place.can_start_block && place.text.starts_with('#');
        if self.fence.is_some() || is_heading || place.text.is_empty() {
            self.end_part();
        }
        self.text(place.text);
        // An empty line in a quote ends the paragraph too.
        if is_heading || place.text.is_empty() {
            self.end_part();
        }
    }

    /// Whether a line is part of the open code. One that stands too far to the left ends it.
    fn is_in_code(&mut self, line: &str, options: &ParseOptions) -> bool {
        let Some(fence) = self.fence.take() else {
            return false;
        };
        if fence.may_end_at(line) {
            return false;
        }
        if !fence.is_closed_by(line, options) {
            self.fence = Some(fence);
        }
        true
    }

    fn text(&mut self, text: &'a str) {
        let depth = self.containers.depth();
        let is_block = text.starts_with(['#', '<']);
        if self
            .part
            .table
            .is_some_and(|table| table != depth || is_block)
        {
            self.end_part();
        }
        if self.part.first == 0 {
            self.part.first = self.cost.lines;
        }
        let part = &mut self.part;
        part.last = self.cost.lines;
        let deep = u64::try_from(depth.0 + depth.1).unwrap_or(u64::MAX);
        part.more = part.more.saturating_add(DEPTH.saturating_mul(square(deep)));
        if part.table.is_some() {
            part.more = part.more.saturating_add(Inline::of(text).cost());
            part.bars += bars(text);
        } else if is_rule(text) && cells(part.above) == cells(text) {
            part.table = Some(depth);
            part.bars += bars(part.above) + bars(text);
        } else {
            part.inside.add(text);
            part.inside.changes += LINE_IN_PARAGRAPH;
        }
        part.above = text;
    }

    fn end_part(&mut self) {
        let part = mem::take(&mut self.part);
        if part.first == 0 {
            return;
        }
        let cost = part.inside.cost().saturating_add(part.more);
        let cost = cost.saturating_add(square(part.bars.saturating_mul(BAR)));
        self.cost.parts = self.cost.parts.saturating_add(cost);
        if cost > self.cost.heaviest.cost {
            self.cost.heaviest = Part {
                first: part.first,
                last: part.last,
                cost,
            };
        }
    }
}

fn bars(line: &str) -> u64 {
    line.bytes().map(|byte| u64::from(byte == b'|')).sum()
}
