// SPDX-License-Identifier: Apache-2.0
//! The spaces of a tab that starts in the margin of a quote or a list and ends in its text.
//!
//! A tab reaches to the next column that is a multiple of four. The marker of a quote or a list can take the first
//! columns of one, and the rest belongs to the text as spaces. The tree does not keep them.

use std::borrow::Cow;
use std::iter::{self, Peekable};

use markdown::mdast::Node;

use super::blocks::Page;
use super::source::{Source, line_at, start_of};

const TAB: usize = 4;
/// What the text of a note is moved to the right.
const NOTE_WIDTH: usize = 4;
const CODE_WIDTH: usize = 4;

/// A block that moves the blocks in it to the right.
pub(super) enum Margin {
    Quote,
    /// A list item or a note.
    Fixed {
        /// The line its marker stands in.
        line: usize,
        /// The column its text starts at in that line.
        start: usize,
        /// How far its other lines are moved to the right.
        width: usize,
    },
}

/// The kind of block whose lines are read.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Lines {
    Html,
    IndentedCode,
    FencedCode,
}

/// The characters of a line, each with its first column and the column behind it.
fn columns(line: &str) -> impl Iterator<Item = (usize, usize, char)> {
    columns_from(0, line)
}

/// The same for the rest of a line that starts at this column.
fn columns_from(first: usize, rest: &str) -> impl Iterator<Item = (usize, usize, char)> {
    let mut column = first;
    rest.chars().map(move |character| {
        let start = column;
        column = match character {
            '\t' => (start / TAB + 1) * TAB,
            _ => start + 1,
        };
        (start, column, character)
    })
}

/// A line that is read once, from its start to its end.
struct Walk<I: Iterator> {
    characters: Peekable<I>,
    /// The column behind the blanks it went past.
    behind: usize,
}

impl<I: Iterator<Item = (usize, usize, char)>> Walk<I> {
    /// The first column from this one on that is no blank, with its character. No later call may ask for an earlier
    /// column than one before it did.
    fn next_text(&mut self, from: usize) -> (usize, Option<char>) {
        while let Some((start, behind, character)) = self.characters.peek().copied() {
            let is_blank = matches!(character, ' ' | '\t');
            if behind > from && !is_blank {
                return (start.max(from), Some(character));
            }
            self.behind = behind;
            self.characters.next();
        }
        (self.behind.max(from), None)
    }
}

fn walk(line: &str) -> Walk<impl Iterator<Item = (usize, usize, char)>> {
    Walk {
        characters: columns(line).peekable(),
        behind: 0,
    }
}

/// The first column from this one on that is no blank, with its character.
fn next_text(line: &str, from: usize) -> (usize, Option<char>) {
    walk(line).next_text(from)
}

/// The column the text of a list item starts at, given the column behind its marker.
fn item_text(line: &str, marker_end: usize) -> usize {
    let (text, character) = next_text(line, marker_end);
    let blank = text - marker_end;
    let wide = blank > TAB || character.is_none();
    if wide {
        return marker_end + 1;
    }
    text
}

/// A tab right behind the marker of a list item, and how many spaces it needs before it to be one column wide. The
/// crate counts a tab as one column there.
pub(super) fn tab_behind_marker(source: Source<'_>, item: &Node) -> (usize, usize) {
    let marker = source.marker_end(item).offset;
    let text = source.from(marker);
    let blank = &text[..text.len() - text.trim_start_matches([' ', '\t']).len()];
    if !blank.contains('\t') {
        return (marker, 0);
    }
    let line = source.line_around(marker);
    let line_start = marker - source.line_start(marker);
    let mut at = 0;
    let mut marker_end = 0;
    for (start, behind, character) in columns(line) {
        if at == line_start {
            marker_end = start;
        }
        if at >= line_start {
            let wide = start > marker_end + TAB || !matches!(character, ' ' | '\t');
            if wide {
                break;
            }
            if character == '\t' {
                let code = next_text(line, marker_end).0 > marker_end + TAB;
                let missing = if code { 0 } else { behind - start - 1 };
                return (marker + at - line_start, missing);
            }
        }
        at += character.len_utf8();
    }
    (marker, 0)
}

/// The column behind a piece of a line that starts at this column.
pub(super) fn column_behind(column: usize, piece: &str) -> usize {
    let last = columns_from(column, piece).last();
    last.map_or(column, |(_, behind, _)| behind)
}

/// The column a byte stands at.
pub(super) fn column_at(source: Source<'_>, offset: usize) -> usize {
    let before = source.between(source.line_start(offset), offset);
    columns(before).last().map_or(0, |(_, behind, _)| behind)
}

/// The column the text of a line starts at.
pub(super) fn indent(line: &str) -> usize {
    next_text(line, 0).0
}

/// The column the text of a list item starts at, in the line of its marker.
pub(super) fn item_column(source: Source<'_>, item: &Node) -> usize {
    let line = source.line_around(start_of(item).offset);
    item_text(line, column_at(source, source.marker_end(item).offset))
}

/// Whether the line that starts at this byte has less indent than the text of a list item.
pub(super) fn is_lazy(source: Source<'_>, item: &Node, line_start: usize) -> bool {
    indent(source.line_around(line_start)) < item_column(source, item)
}

/// The column behind the margins that start in no earlier line.
fn text_column(line: &str, number: usize, margins: &[Margin]) -> usize {
    let mut column = 0;
    let mut inner = margins;
    let mut line_walk = walk(line);
    for (index, margin) in margins.iter().enumerate() {
        if let Margin::Fixed { line, start, .. } = margin
            && *line == number
        {
            column = *start;
            inner = &margins[index + 1..];
        }
    }
    for margin in inner {
        let (text, character) = line_walk.next_text(column);
        column = match margin {
            Margin::Quote if character == Some('>') => {
                let behind = text + 1;
                behind + usize::from(line_walk.next_text(behind).0 > behind)
            }
            Margin::Quote => column,
            Margin::Fixed { width, .. } => text.min(column + width),
        };
    }
    column
}

/// How much of a tab lies behind a column that cuts it in two.
fn cut_tab(line: &str, column: usize) -> usize {
    let cut = columns(line).find(|(start, behind, _)| *start < column && column < *behind);
    cut.map_or(0, |(_, behind, _)| behind - column)
}

/// How far a quote, a list item or a note in these margins moves its text to the right.
pub(super) fn margin_of(source: Source<'_>, node: &Node, margins: &[Margin]) -> Margin {
    if matches!(node, Node::Blockquote(_)) {
        return Margin::Quote;
    }
    let place = start_of(node);
    let line = source.line_around(place.offset);
    let before = text_column(line, place.line, margins);
    let (marker, _) = next_text(line, before);
    let (start, width) = if let Node::ListItem(_) = node {
        let start = item_text(line, marker + source.marker_width(node));
        (start, start - before)
    } else {
        let label = source.of(node).find("]:").map_or(0, |at| at + 2);
        (next_text(line, marker + label).0, NOTE_WIDTH)
    };
    Margin::Fixed {
        line: place.line,
        start,
        width,
    }
}

impl<'a> Page<'a> {
    /// The text of a block with the spaces its tree lost.
    pub(super) fn with_cut_tabs(&self, node: &Node, text: &'a str, kind: Lines) -> Cow<'a, str> {
        if !self.source.of(node).contains('\t') {
            return Cow::Borrowed(text);
        }
        let place = start_of(node);
        let first = self.source.line_around(place.offset);
        let fence = next_text(first, 0).0;
        let fence = fence - text_column(first, place.line, &self.margins).min(fence);
        let mut source = self.source.lines_from(place.offset);
        let mut number = place.line;
        if kind == Lines::FencedCode {
            source = line_at(source).2;
            number += 1;
        }
        let mut whole = String::with_capacity(text.len() + TAB);
        let mut rest = text;
        while !rest.is_empty() {
            let (line, ending, after) = line_at(rest);
            let (source_line, _, source_after) = line_at(source);
            let margin = text_column(source_line, number, &self.margins);
            let text_start = match kind {
                Lines::Html => margin,
                Lines::IndentedCode => margin + CODE_WIDTH,
                Lines::FencedCode => next_text(source_line, margin).0.min(margin + fence),
            };
            let before = source_line.len().saturating_sub(line.len());
            if source_line.as_bytes()[..before].ends_with(b"\t") {
                whole.extend(iter::repeat_n(' ', cut_tab(source_line, text_start)));
            }
            whole.push_str(line);
            whole.push_str(ending);
            rest = after;
            source = source_after;
            number += 1;
        }
        Cow::Owned(whole)
    }
}
