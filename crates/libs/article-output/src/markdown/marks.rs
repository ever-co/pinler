// SPDX-License-Identifier: Apache-2.0
//! The marks the crate needs to read a text as the old library did.
//!
//! Most of them are a space of a kind the text does not hold. A line that starts with one starts no block, and the tree
//! loses it again.
//!
//! - A line right below a table is one more row, also when it starts with `*`, `_` or a backtick.
//! - A heading keeps a `#` its text starts with, as in `## #1 tip`.
//! - A line that could not end a paragraph goes on with it, also when the paragraph is the first one behind a list or a
//!   quote. The old library took a list right behind code that is marked by its indent the same way.
//! - Dashes right below a heading or a definition are a line across the page.
//! - A tab behind the marker of a list item is as wide as the spaces it stands for.
//! - A line with bars at the end of a text in a list or a quote, or right above one, is no part of the next table.
//! - An address right behind the `>` of a quote is an address.
//! - A tag right behind the text of a list is part of the list, see [`before_tag`].
//! - The head of a table can start with what starts another block, see [`before_head`].

use std::iter;

use markdown::mdast::Node;

use super::bars::Bars;
use super::columns::tab_behind_marker;
use super::heads::before_head;
use super::place::last_block;
use super::reading::Reader;
use super::source::{Source, end_of, ends_container, line_at, start_of};
use super::steps::holds_blocks;
use super::tags::{before_first_line, before_tag};

const BLANKS: [char; 2] = [' ', '\t'];

/// A mark and its place.
pub(super) type Mark = (usize, char);

/// The marks that are missing in a text.
#[derive(Default)]
struct Missing {
    marks: Vec<Mark>,
    /// Those before the tabs behind the markers of list items.
    tabs: Vec<Mark>,
    /// Those that end a text before a tag.
    tags: Vec<TagMarks>,
    /// Those behind the bars at the ends of lines, for each text.
    bars: Vec<Bars>,
}

struct TagMarks {
    at: usize,
    /// Where the block above it starts. A mark in that block can take the tag into it.
    above: usize,
    marks: Vec<Mark>,
    /// Whether more lines follow in the same block. They will be read again, and so will all text behind them.
    more_lines: bool,
}

/// The marks that are missing, in the order of the text. Some of them show only when the first ones are in it.
pub(super) fn missing_marks(
    source: Source<'_>,
    root: &Node,
    space: char,
    reader: &Reader<'_>,
) -> Vec<Mark> {
    let has_tags = reader.options.constructs.html_flow;
    let mut missing = Missing::default();
    let mut waiting = vec![root];
    while let Some(node) = waiting.pop() {
        let children = node.children().map_or(&[][..], Vec::as_slice);
        let mut waits = false;
        for (index, child) in children.iter().enumerate() {
            let before = &children[..index];
            // The block before it will be read again, which can take in the tag.
            let tag = if has_tags && !waits {
                tag_marks(source, root, node, before, child, reader)
            } else {
                Vec::new()
            };
            waits = !tag.is_empty();
            if waits {
                let at = start_of(child).offset;
                missing.tags.push(TagMarks {
                    at,
                    above: start_of(last_block(source, root, at).block).offset,
                    marks: tag,
                    more_lines: end_of(child).line > start_of(child).line,
                });
                continue;
            }
            let found = line_marks(source, before, child, space, reader);
            waits = !found.is_empty();
            if waits {
                // It will be read as another block, so the marks inside it wait for the next round.
                missing.marks.extend(found);
                continue;
            }
            waiting.push(child);
            if let Node::Paragraph(_) = child {
                let next = children.get(index + 1);
                missing.bars.push(Bars::of(source, node, child, next));
                if let Node::ListItem(_) | Node::Blockquote(_) = node {
                    missing.marks.extend(before_sites(source, child));
                }
            }
        }
        match node {
            Node::Heading(_) => {
                let found = in_heading(source, node).map(|at| (at, space));
                missing.marks.extend(found);
            }
            Node::Paragraph(_) => {
                let found = in_dashes(source, node).map(|at| (at, ' '));
                missing.marks.extend(found);
            }
            _ => missing.tabs.extend(tabs_in_marker(source, node)),
        }
    }
    missing.first_ones(space)
}

impl Missing {
    /// The marks that can be set now: only tags behind a tag, and none of them when its block has more lines, no tag
    /// behind a tab, which can move the list the tag belongs to, and none in a text like a table behind anything else.
    fn first_ones(mut self, space: char) -> Vec<Mark> {
        self.tags.sort_by_key(|tag| tag.at);
        let waits_from = self.tags.first().map_or(usize::MAX, |tag| tag.at);
        let last_tag = self.tags.iter().find(|tag| tag.more_lines);
        let last_tag = last_tag.map_or(usize::MAX, |tag| tag.at);
        let moved_from = self.tabs.iter().map(|(at, _)| *at).min();
        let moved_from = moved_from.unwrap_or(usize::MAX);
        let first = self.first_place();
        let mut marks = self.marks;
        marks.append(&mut self.tabs);
        let mut waiting = Vec::new();
        for bars in self.bars {
            let waits = bars.like_table && bars.places.first() > first.as_ref();
            let found = bars.places.into_iter().map(|at| (at, space));
            let list = if waits { &mut waiting } else { &mut marks };
            list.extend(found);
        }
        let mut tags = Vec::new();
        for mut tag in self.tags {
            let above = tag.above..tag.at;
            let mut before = marks.iter().chain(&waiting);
            let waits = before.any(|(at, _)| above.contains(at));
            if tag.at <= last_tag && tag.at < moved_from && !waits {
                tags.append(&mut tag.marks);
            }
        }
        marks.retain(|(at, _)| *at < waits_from);
        marks.append(&mut tags);
        // Marks at the same place keep their order.
        marks.sort_by_key(|(at, _)| *at);
        marks
    }

    /// The first place in the text that needs a mark.
    fn first_place(&self) -> Option<usize> {
        let marks = self.marks.iter().chain(&self.tabs).map(|(at, _)| *at);
        let tags = self.tags.iter().map(|tag| tag.at);
        let bars = self.bars.iter().filter_map(|bars| bars.places.first());
        marks.chain(tags).chain(bars.copied()).min()
    }
}

/// The marks of a tag that stands in the text of a list, a quote or a note right above it, or that starts one of them.
fn tag_marks(
    source: Source<'_>,
    root: &Node,
    parent: &Node,
    before: &[Node],
    block: &Node,
    reader: &Reader<'_>,
) -> Vec<Mark> {
    match (before.last(), block) {
        (Some(list), Node::Html(_))
            if holds_blocks(list) && as_next_line(source, block, reader).is_some() =>
        {
            before_tag(source, root, list, block, reader)
        }
        (None, Node::Paragraph(_)) if holds_blocks(parent) => {
            before_first_line(source, block, reader)
        }
        _ => Vec::new(),
    }
}

/// The spaces that are missing before the tab behind the marker of a list item. Another block has none.
pub(super) fn tabs_in_marker(source: Source<'_>, node: &Node) -> impl Iterator<Item = Mark> {
    let (at, missing) = match node {
        Node::ListItem(_) => tab_behind_marker(source, node),
        _ => (0, 0),
    };
    iter::repeat_n((at, ' '), missing)
}

/// The marks a block needs to be read as another one: its first line, or more of them, should have been part of the block
/// before it, or it holds the head of a table.
fn line_marks(
    source: Source<'_>,
    before: &[Node],
    block: &Node,
    space: char,
    reader: &Reader<'_>,
) -> Vec<Mark> {
    let follows = |last| start_of(block).line == end_of(last).line + 1;
    let last = before.last();
    if let Some(table @ Node::Table(_)) = last
        && follows(table)
    {
        return rows(source, block, space);
    }
    let mark = last.and_then(|last| line_mark(source, before, last, block, space, reader));
    let mark = mark.map(|mark| (start_of(block).offset, mark));
    let head = || match block {
        Node::Paragraph(_) | Node::Heading(_) => before_head(source, block).map(|at| (at, space)),
        _ => None,
    };
    mark.or_else(head).into_iter().collect()
}

/// The marks in the text right below a table. Its first line is a row, and so are the others that start as text.
fn rows(source: Source<'_>, block: &Node, space: char) -> Vec<Mark> {
    let whole = source.of(block);
    let is_text = match block {
        Node::Paragraph(_) => true,
        // The underline of a heading is no row.
        Node::Heading(_) => !whole.trim_start_matches(BLANKS).starts_with('#'),
        _ => false,
    };
    if !is_text {
        return Vec::new();
    }
    let mut at = start_of(block).offset;
    let mut marks = vec![(at, space)];
    while let Some((_, next)) = source.next_line_ending(at) {
        if next >= end_of(block).offset {
            break;
        }
        let (line, _, _) = line_at(source.from(next));
        let text = line.trim_start_matches(BLANKS);
        let start = next + line.len() - text.len();
        if text.len() > 1 && text.starts_with(['*', '_', '`', '~', '#']) {
            marks.push((start, space));
        }
        at = next;
    }
    marks
}

/// The mark in front of a block that should have been a line of the one before it.
fn line_mark(
    source: Source<'_>,
    before: &[Node],
    last: &Node,
    block: &Node,
    space: char,
    reader: &Reader<'_>,
) -> Option<char> {
    let starts_next_line = start_of(block).line == end_of(last).line + 1;
    match last {
        Node::Code(_) if source.is_indented_code(last) => {
            let one_line = start_of(last).line == end_of(last).line;
            let alone = one_line && ends_container(&before[..before.len() - 1], last);
            let is_text = !alone && matches!(block, Node::List(_));
            let is_text = is_text && as_next_line(source, block, reader).is_some();
            is_text.then_some(space)
        }
        Node::Paragraph(_) if starts_next_line && is_first_behind_container(before) => {
            match as_next_line(source, block, reader)? {
                Node::Paragraph(_) => Some(space),
                // One dash is a list item without text, two are the line under a heading.
                _ => Some('-'),
            }
        }
        Node::Definition(_) if starts_next_line && is_first_behind_container(before) => {
            let is_list = matches!(block, Node::List(_));
            let is_text = is_list && as_next_line(source, block, reader).is_some();
            is_text.then_some(space)
        }
        _ => None,
    }
}

/// Whether the last block is one line right behind a list, a quote or a note.
fn is_first_behind_container(before: &[Node]) -> bool {
    let [.., container, last] = before else {
        return false;
    };
    let one_line = start_of(last).line == end_of(last).line;
    let is_container = matches!(
        container,
        Node::List(_) | Node::Blockquote(_) | Node::FootnoteDefinition(_)
    );
    one_line && is_container
}

/// What the first line of a block makes of a paragraph right above it, when it goes on with it: a paragraph of two
/// lines, or a heading.
fn as_next_line(source: Source<'_>, block: &Node, reader: &Reader<'_>) -> Option<Node> {
    let can_be_text = matches!(
        block,
        Node::List(_) | Node::Html(_) | Node::Definition(_) | Node::Code(_)
    );
    if !can_be_text {
        return None;
    }
    let (line, _, _) = line_at(source.from(start_of(block).offset));
    let mut root = reader.tree_of(&format!("a\n{line}"))?;
    let blocks = root.children_mut()?;
    if blocks.len() > 1 {
        return None;
    }
    blocks.pop()
}

/// The marks before the addresses right behind the `>` of a quote that start with `www.`. The crate misses them.
fn before_sites(source: Source<'_>, paragraph: &Node) -> Vec<Mark> {
    let mut marks = Vec::new();
    let mut at = start_of(paragraph).offset;
    while at < end_of(paragraph).offset {
        let (line, ending, _) = line_at(source.from(at));
        let text = line.trim_start_matches([' ', '\t', '>']);
        let start = at + line.len() - text.len();
        let begins = text.get(..4);
        let is_site = begins.is_some_and(|begins| begins.eq_ignore_ascii_case("www."));
        if is_site && source.between(0, start).ends_with('>') {
            marks.push((start, ' '));
        }
        at += line.len() + ending.len().max(1);
    }
    marks
}

/// Dashes that became text.
fn in_dashes(source: Source<'_>, paragraph: &Node) -> Option<usize> {
    let (line, _, _) = line_at(source.of(paragraph));
    let line = line.trim_end_matches(BLANKS);
    let is_line_across = line.len() > 2 && line.bytes().all(|byte| byte == b'-');
    is_line_across.then(|| start_of(paragraph).offset + 1)
}

/// The places in a heading before a `#` its text starts with, and before those it ends with ahead of the closing ones.
fn in_heading(source: Source<'_>, heading: &Node) -> impl Iterator<Item = usize> {
    let whole = source.of(heading);
    let marked = whole.trim_start_matches(BLANKS);
    let text = marked.trim_start_matches('#').trim_start_matches(BLANKS);
    let is_marked = marked.starts_with('#') && !whole.contains(['\r', '\n']);
    let start = start_of(heading).offset + whole.len() - text.len();
    let text = if is_marked {
        without_closing_marks(text)
    } else {
        ""
    };
    let last = last_word(text);
    let at_start = text.starts_with('#').then_some(start);
    let at_end = (last > 0 && is_marks(&text[last..])).then_some(start + last);
    at_start.into_iter().chain(at_end)
}

fn without_closing_marks(text: &str) -> &str {
    let text = text.trim_end_matches(BLANKS);
    let last = last_word(text);
    if is_marks(&text[last..]) {
        return text[..last].trim_end_matches(BLANKS);
    }
    text
}

/// Where the last word of a text starts.
fn last_word(text: &str) -> usize {
    text.rfind(BLANKS).map_or(0, |at| at + 1)
}

fn is_marks(word: &str) -> bool {
    !word.is_empty() && word.bytes().all(|byte| byte == b'#')
}
