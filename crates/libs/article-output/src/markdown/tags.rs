// SPDX-License-Identifier: Apache-2.0
//! A tag on a line of its own, right behind the text of a list, a quote or a note.
//!
//! The old library read it as part of the list or the quote. The crate ends the list there. With the start of a line
//! in the list, and a tag before it that can follow text, the crate reads it like the old library.
//!
//! The crate also takes such a tag for text when it is the first line of a quote or a list right behind text.

use markdown::mdast::Node;

use super::given::GivenText;
use super::marks::Mark;
use super::place::{last_block, line_start};
use super::reading::Reader;
use super::source::{Source, end_of, line_at, start_of};

/// A tag that ends the text before it. The tree loses it again.
const TAG: &str = "<p>";

/// What the line of a tag needs before it to be part of the list or the quote it follows.
pub(super) fn before_tag(
    source: Source<'_>,
    root: &Node,
    list: &Node,
    tag: &Node,
    reader: &Reader<'_>,
) -> Vec<Mark> {
    let at = start_of(tag).offset;
    let above = last_block(source, root, at);
    let follows = end_of(above.block).line + 1 == start_of(tag).line;
    let is_text = matches!(above.block, Node::Paragraph(_) | Node::Definition(_));
    // The old library left the tag alone in the last line of a text.
    let is_last_line = source.next_line_ending(at).is_none();
    // The block above can be a tag that will be read as one in the next round.
    let is_text = is_text && before_first_line(source, above.block, reader).is_empty();
    if !follows || !is_text || is_last_line {
        return Vec::new();
    }
    let list_start = start_of(list).offset;
    let inside = above.around.iter();
    let inside = inside.filter(|(block, _)| start_of(block).offset >= list_start);
    let start = line_start(inside) + TAG;
    start.chars().map(|character| (at, character)).collect()
}

/// What a paragraph needs before it that is such a tag in its first line.
pub(super) fn before_first_line(
    source: Source<'_>,
    paragraph: &Node,
    reader: &Reader<'_>,
) -> Vec<Mark> {
    let (line, _, _) = line_at(source.of(paragraph));
    let text = line.trim_start_matches([' ', '\t']);
    if !text.starts_with('<') {
        return Vec::new();
    }
    let alone = reader.tree_of(text);
    let blocks = alone.as_ref().and_then(Node::children);
    let is_tag = blocks.is_some_and(|blocks| matches!(blocks[..], [Node::Html(_)]));
    let at = start_of(paragraph).offset + line.len() - text.len();
    let tag = TAG.chars().filter(|_| is_tag);
    tag.map(|character| (at, character)).collect()
}

/// Takes the tag out of the tree that was only there for the crate.
pub(super) fn take_out(node: &mut Node, given: &GivenText) {
    let start = start_of(node).offset;
    if let Node::Html(html) = node
        && let Some(at) = html.value.find(TAG)
        && html.value[..at].trim_start_matches([' ', '\t']).is_empty()
        && given.is_added(start + at)
    {
        html.value.replace_range(at..at + TAG.len(), "");
    }
}
