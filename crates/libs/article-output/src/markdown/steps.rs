// SPDX-License-Identifier: Apache-2.0
//! The blocks of a text as a row of steps, with the line ends between them, and which of its lists are loose.

use markdown::mdast::{List, Node};

use super::source::{End, Source, end_of, start_of};

/// One step of writing the blocks of a text.
pub(super) enum Step<'a> {
    /// A quote, a list item or a note begins.
    Open(&'a Node),
    /// A list begins. The items of a loose one hold paragraphs.
    OpenList { list: &'a List, loose: bool },
    /// A block that holds other blocks ends.
    Close(&'a Node),
    /// A block without other blocks in it.
    Leaf(&'a Node),
    /// Code that is marked by its indent. The tree can hold one such block in parts, split at its empty lines.
    IndentedCode(&'a [Node]),
    /// The line end behind a block.
    LineEnding(&'a str),
}

/// A block that holds others, while its steps are made.
struct Frame<'a> {
    node: &'a Node,
    /// The blocks in it.
    children: &'a [Node],
    /// How many of them have their steps.
    done: usize,
    /// The step that opened the list, for a list and its items.
    list: Option<usize>,
    /// Whether it is the last item of its list.
    is_last_item: bool,
    /// Where its content ends so far.
    end: Option<End>,
}

struct Steps<'a> {
    source: Source<'a>,
    made: Vec<Step<'a>>,
    frames: Vec<Frame<'a>>,
}

/// The steps of a whole text.
pub(super) fn steps<'a>(source: Source<'a>, root: &'a Node) -> Vec<Step<'a>> {
    let mut making = Steps {
        source,
        made: Vec::new(),
        frames: vec![Frame::new(root, None)],
    };
    while let Some(frame) = making.frames.last_mut() {
        let children = frame.children;
        let Some(child) = children.get(frame.done) else {
            making.leave();
            continue;
        };
        let code = source.indented_code_at(children, frame.done);
        frame.done += code.len().max(1);
        if code.is_empty() {
            making.enter(child);
        } else {
            making.enter_code(code);
        }
    }
    making.made
}

/// Whether a block can hold others.
pub(super) fn holds_blocks(node: &Node) -> bool {
    matches!(
        node,
        Node::Blockquote(_) | Node::List(_) | Node::ListItem(_) | Node::FootnoteDefinition(_)
    )
}

impl<'a> Frame<'a> {
    fn new(node: &'a Node, end: Option<End>) -> Self {
        Self {
            node,
            children: node.children().map_or(&[][..], Vec::as_slice),
            done: 0,
            list: None,
            is_last_item: false,
            end,
        }
    }

    fn at_last_child(&self) -> bool {
        self.done == self.children.len()
    }
}

impl<'a> Steps<'a> {
    fn enter(&mut self, child: &'a Node) {
        self.loosen_after_empty_line(start_of(child).line);
        if !holds_blocks(child) {
            self.made.push(Step::Leaf(child));
            self.finish_child(end_of(child));
            return;
        }
        let mut frame = Frame::new(child, None);
        match child {
            Node::List(list) => {
                frame.list = Some(self.made.len());
                let loose = false;
                self.made.push(Step::OpenList { list, loose });
            }
            Node::ListItem(_) => {
                let list = self.frames.last();
                frame.list = list.and_then(|list| list.list);
                frame.is_last_item = list.is_some_and(Frame::at_last_child);
                frame.end = Some(self.source.marker_end(child));
                self.made.push(Step::Open(child));
            }
            _ => self.made.push(Step::Open(child)),
        }
        self.frames.push(frame);
    }

    fn enter_code(&mut self, parts: &'a [Node]) {
        if let [first, .., last] | [first @ last] = parts {
            self.loosen_after_empty_line(start_of(first).line);
            self.made.push(Step::IndentedCode(parts));
            self.finish_child(end_of(last));
        }
    }

    /// A list is loose when an empty line stands between two of its items or between two blocks of one item.
    fn loosen_after_empty_line(&mut self, line: usize) {
        let Some(frame) = self.frames.last() else {
            return;
        };
        let Some((list, end)) = frame.list.zip(frame.end) else {
            return;
        };
        if line <= end.line + 1 {
            return;
        }
        if let Some(Step::OpenList { loose, .. }) = self.made.get_mut(list) {
            *loose = true;
        }
    }

    fn leave(&mut self) {
        let Some(frame) = self.frames.pop() else {
            return;
        };
        if self.frames.is_empty() {
            return;
        }
        self.made.push(Step::Close(frame.node));
        let own = || self.source.content_end(frame.node);
        let end = match frame.node {
            Node::List(_) | Node::ListItem(_) => frame.end.unwrap_or_else(own),
            // A line that holds nothing but the marker of the quote belongs to it.
            _ => frame.end.map_or_else(own, |end| end.max(own())),
        };
        self.finish_child(end);
    }

    /// Notes where the last child ended, and takes over the line end behind it.
    fn finish_child(&mut self, end: End) {
        let Some(frame) = self.frames.last_mut() else {
            return;
        };
        frame.end = Some(end);
        let last = frame.at_last_child();
        // The line end behind the last block of a quote, a list or a note stands behind the whole of it.
        let written = match frame.node {
            Node::Root(_) => true,
            Node::List(_) => false,
            Node::ListItem(_) => !(last && frame.is_last_item),
            _ => !last || self.source.content_end(frame.node) > end,
        };
        if !written {
            return;
        }
        if let Some(ending) = self.source.line_ending_after(end.offset) {
            self.made.push(Step::LineEnding(ending));
        }
    }
}
