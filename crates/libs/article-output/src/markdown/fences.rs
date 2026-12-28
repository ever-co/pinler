// SPDX-License-Identifier: Apache-2.0
//! Closes code in a list or a note that has no closing fence.
//!
//! The crate loses count of its lists when another item follows such code right away: it puts the item in a list of its
//! own, or it stops when the item is of the other kind. A closing line keeps the two apart.

use markdown::ParseOptions;

use super::code::is_unclosed_fence;
use super::columns::{Margin, column_at, indent};
use super::place::{Place, line_start};
use super::source::{Source, end_of};

/// The first column the text of a list item can start at.
const ITEM_COLUMN: usize = 2;
/// How far a closing fence can always be moved to the right.
const FENCE_INDENT: usize = 3;

/// A fence that may still be open.
#[derive(Clone, Copy)]
pub(super) struct Fence {
    mark: char,
    length: usize,
    /// A line that starts at this column or behind it is part of the code.
    column: usize,
}

/// Code without a closing fence at the end of a text.
pub(super) struct CodeAtEnd {
    /// The line that would close it.
    pub(super) closing: String,
    /// The place of that line.
    pub(super) end: usize,
    /// The column the text of the outermost block around it starts at.
    pub(super) column: usize,
}

/// Code at the end of a text that has no closing fence and can go on in the next line.
pub(super) fn open_code(source: Source<'_>, place: &Place<'_>) -> Option<CodeAtEnd> {
    if !is_unclosed_fence(source, place.block) {
        return None;
    }
    let column = match place.around.first() {
        None => 0,
        Some((_, Margin::Fixed { width, .. })) => *width,
        // A quote stays apart from what follows by itself.
        Some((_, Margin::Quote)) => return None,
    };
    let quote = place
        .around
        .iter()
        .find(|(_, margin)| matches!(margin, Margin::Quote));
    // An empty line ends a quote, and code in it, but no list item.
    let behind_quote = quote.and_then(|(quote, _)| source.next_line_ending(end_of(quote).offset));
    let end = behind_quote.map_or(source.from(0).len(), |(_, behind)| behind);
    let (mark, length) = fence_at_start(source.of(place.block))?;
    let mut closing = line_start(place.around.iter());
    closing.extend(std::iter::repeat_n(mark, length));
    Some(CodeAtEnd {
        closing,
        end,
        column,
    })
}

/// Whether a line starts with the marker of a list item.
pub(super) fn starts_item(line: &str) -> bool {
    let text = line.trim_start();
    let number = text.trim_start_matches(|one: char| one.is_ascii_digit());
    let marks: &[char] = if number.len() < text.len() {
        &['.', ')']
    } else {
        &['-', '+', '*']
    };
    let behind = number.strip_prefix(marks);
    behind.is_some_and(|behind| behind.is_empty() || behind.starts_with([' ', '\t']))
}

/// The mark of the fence a text starts with, and how often it stands there.
fn fence_at_start(text: &str) -> Option<(char, usize)> {
    let mark = text.chars().next().filter(|one| matches!(one, '`' | '~'))?;
    let length = text.len() - text.trim_start_matches(mark).len();
    (length > 2).then_some((mark, length))
}

impl Fence {
    /// The fence a line opens, also behind the markers of lists, quotes and notes.
    pub(super) fn opened_by(line: &str, options: &ParseOptions) -> Option<Self> {
        let at = line.find("```").into_iter().chain(line.find("~~~")).min()?;
        let (before, fence) = line.split_at(at);
        let (mark, length) = fence_at_start(fence)?;
        let is_marker = |one: char| one.is_ascii_digit() || " \t>-+*.)".contains(one);
        let has_notes = options.constructs.gfm_footnote_definition;
        let in_note = has_notes && before.trim_end().ends_with("]:");
        let in_containers = in_note || before.chars().all(is_marker);
        let is_code_in_text = mark == '`' && fence[length..].contains('`');
        if !in_containers || is_code_in_text {
            return None;
        }
        let first_quote = before.find('>').unwrap_or(at);
        let column = column_at(Source::new(line), first_quote);
        // Such a quote stands in nothing else.
        if first_quote < at && column < ITEM_COLUMN {
            return None;
        }
        Some(Self {
            mark,
            length,
            column,
        })
    }

    /// Whether a line closes the code. Code in a list or a quote may have ended before the line, which can then open code
    /// of its own, so only code that stands in nothing else is closed for sure.
    pub(super) fn is_closed_by(&self, line: &str, options: &ParseOptions) -> bool {
        let farthest = if options.constructs.code_indented {
            FENCE_INDENT
        } else {
            usize::MAX
        };
        let text = line.trim_matches([' ', '\t']);
        let marks = text.chars().filter(|one| *one == self.mark).count();
        let only_marks = marks == text.chars().count();
        let is_fence = only_marks && marks >= self.length;
        self.column == 0 && is_fence && indent(line) <= farthest
    }

    /// The same fence with the column its code really starts at.
    pub(super) fn in_column(self, column: usize) -> Self {
        Self { column, ..self }
    }

    /// Whether a line starts too far to the left for the code.
    pub(super) fn may_end_at(&self, line: &str) -> bool {
        indent(line) < self.column && !line.trim_start().is_empty()
    }
}
