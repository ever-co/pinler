// SPDX-License-Identifier: Apache-2.0
//! Reads Markdown into a tree, the way the library the product used before read it.
//!
//! The crate `markdown` is made after that library and reads nearly everything alike. Where it does not, a text is
//! given to it with stand-ins for some characters and with a mark more in some places, and the tree is put right behind
//! it.

use std::panic::{AssertUnwindSafe, catch_unwind};

use markdown::mdast::Node;
use markdown::unist::Point;
use markdown::{Options, ParseOptions, to_html_with_options, to_mdast};

use super::code::is_unclosed_fence;
use super::given::GivenText;
use super::marks::missing_marks;
use super::place::last_block;
use super::prepare::prepared;
use super::source::{Source, end_of, last_line_ending, line_ending, start_of};
use super::stand_ins::StandIns;
use super::tags;
use crate::work::Work;

/// Each round can bring to light one more line that needs a mark. Articles need one or two.
const MIN_ROUNDS: usize = 20;
const MAX_ROUNDS: usize = 200;
/// How much text is read for more rounds than the lowest number.
const MAX_BYTES: usize = 4_000_000;

/// Reads texts with the same extensions, and counts the work.
pub(super) struct Reader<'a> {
    pub(super) options: ParseOptions,
    work: &'a Work,
}

impl<'a> Reader<'a> {
    pub(super) fn new(options: ParseOptions, work: &'a Work) -> Self {
        Self { options, work }
    }

    /// Reads a text into a tree. None when the crate cannot, or when it would take too long.
    ///
    /// The crate stops the thread in places it takes to be out of reach. The known ones are kept from it. One more must
    /// not take the server's work with it.
    pub(super) fn tree_of(&self, text: &str) -> Option<Node> {
        if !self.work.allows(text) {
            return None;
        }
        let read = catch_unwind(AssertUnwindSafe(|| to_mdast(text, &self.options)));
        read.ok()?.ok()
    }
}

/// Reads a text as it stands, without what is put right for the HTML of articles.
pub(crate) fn read(text: &str, options: ParseOptions, work: &Work) -> Option<Node> {
    Reader::new(options, work).tree_of(text)
}

/// A text and its tree.
pub(super) struct Reading {
    pub(super) text: GivenText,
    pub(super) root: Node,
}

impl Reading {
    /// Reads a text. None when the crate cannot, and no such text is known.
    pub(super) fn new(markdown: &str, work: &Work) -> Option<Self> {
        let stand_ins = StandIns::new(markdown);
        let given = stand_ins.put_in(markdown);
        let reader = Reader::new(ParseOptions::gfm(), work);
        let (given, mut root) = marked(given, &reader, stand_ins.space())?;
        complete(&mut root, &given, &stand_ins, work);
        Some(Self { text: given, root })
    }

    /// Lets go of the tree and keeps the text.
    pub(super) fn into_text(self) -> GivenText {
        take_apart(self.root);
        self.text
    }
}

/// Reads a text again and again, each time with the marks that showed to be missing.
pub(super) fn marked(
    text: String,
    reader: &Reader<'_>,
    space: Option<char>,
) -> Option<(GivenText, Node)> {
    let rounds = MAX_BYTES / (text.len() + 1);
    let mut given = prepared(&GivenText::new(text), reader, space);
    let mut root = reader.tree_of(&given.text)?;
    for _ in 0..rounds.clamp(MIN_ROUNDS, MAX_ROUNDS) {
        let source = Source::new(&given.text);
        let marks = space.map(|space| missing_marks(source, &root, space, reader));
        let marks = marks.unwrap_or_default();
        if marks.is_empty() {
            break;
        }
        take_apart(root);
        given = prepared(&given.with_marks(&marks), reader, space);
        root = reader.tree_of(&given.text)?;
    }
    Some((given, root))
}

/// Drops a tree one node at a time. Dropped as a whole, a tree of many thousand levels would use up the stack.
pub(crate) fn take_apart(root: Node) {
    let mut waiting = vec![root];
    while let Some(mut node) = waiting.pop() {
        if let Some(children) = node.children_mut() {
            waiting.append(children);
        }
    }
}

/// Puts the descriptions of pictures right, and the characters back that stand-ins took the place of. A line that was
/// added to close code is no part of the blocks it ends.
fn complete(root: &mut Node, given: &GivenText, stand_ins: &StandIns, work: &Work) {
    if let Some(end) = end_of_open_code(Source::new(&given.text), root) {
        set_end(root, &end);
    }
    let mut waiting = vec![root];
    while let Some(node) = waiting.pop() {
        let whole = whole_description(Source::new(&given.text).of(node), work);
        if let (Node::Image(image), Some(whole)) = (&mut *node, whole) {
            image.alt = whole;
        }
        tags::take_out(node, given);
        stand_ins.take_out(node);
        if let Some(position) = node.position_mut()
            && let Some(start) = given.added_line(position.end.offset)
        {
            position.end = Point::new(position.end.line, 1, start);
        }
        let end = node.position().map(|position| position.end.clone());
        let children = node.children_mut().into_iter().flatten();
        waiting.extend(children.map(|child| ending_inside(child, end.as_ref())));
    }
}

/// Where code without a closing fence ends when it is the last of the text. In a quote, the crate counts the last line
/// end in, and the old library did not. In a list it can be the other way round.
fn end_of_open_code(source: Source<'_>, root: &Node) -> Option<Point> {
    let place = last_block(source, root, usize::MAX);
    let is_note = matches!(place.around.first(), Some((Node::FootnoteDefinition(_), _)));
    if place.around.is_empty() || is_note || !is_unclosed_fence(source, place.block) {
        return None;
    }
    let end = end_of(place.block);
    let behind = source.from(end.offset);
    let mut around = place.around.iter();
    if around.any(|(block, _)| matches!(block, Node::Blockquote(_))) {
        let ending = last_line_ending(source.from(start_of(place.block).offset))?;
        let counted = behind.is_empty();
        return counted.then(|| Point::new(end.line - 1, 1, end.offset - ending.len()));
    }
    let is_ending = line_ending(behind).is_some_and(|ending| ending == behind);
    is_ending.then(|| Point::new(end.line + 1, 1, end.offset + behind.len()))
}

/// Sets the end of the last block of a text, and of all it stands in.
fn set_end(root: &mut Node, end: &Point) {
    let mut node = root;
    while let Some(last) = node.children_mut().and_then(|blocks| blocks.last_mut()) {
        if let Some(position) = last.position_mut() {
            position.end = end.clone();
        }
        node = last;
    }
}

/// Code without its closing fence can reach a line further in the tree than the list item it stands in.
fn ending_inside<'a>(child: &'a mut Node, parent_end: Option<&Point>) -> &'a mut Node {
    if let Some((position, end)) = child.position_mut().zip(parent_end)
        && position.end.offset > end.offset
    {
        position.end = end.clone();
    }
    child
}

/// The tree leaves out a picture that stands in the description of another one, and the end of a line that breaks. The
/// crate writes both when it writes HTML itself.
fn whole_description(picture: &str, work: &Work) -> Option<String> {
    let description = picture.strip_prefix("![")?;
    if !description.contains(['!', '\r', '\n']) {
        return None;
    }
    if !work.allows(picture) {
        return None;
    }
    let html = to_html_with_options(picture, &Options::gfm()).ok()?;
    let (_, description) = html
        .strip_prefix("<p><img src=\"")?
        .split_once("\" alt=\"")?;
    let (description, _) = description.split_once('"')?;
    let description = description.replace("&lt;", "<").replace("&gt;", ">");
    Some(description.replace("&quot;", "\"").replace("&amp;", "&"))
}
