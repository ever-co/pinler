// SPDX-License-Identifier: Apache-2.0
//! The Markdown a tree was read from, and where its parts stand in it.

use markdown::mdast::Node;
use markdown::unist::Point;

/// The Markdown of the text.
#[derive(Clone, Copy)]
pub(super) struct Source<'a> {
    text: &'a str,
}

/// Where a part of the text ends.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct End {
    /// The byte behind it.
    pub(super) offset: usize,
    /// The line of that byte, from 1.
    pub(super) line: usize,
}

impl From<&Point> for End {
    fn from(point: &Point) -> Self {
        Self {
            offset: point.offset,
            line: point.line,
        }
    }
}

const START: End = End { offset: 0, line: 1 };

/// Where a node starts.
pub(super) fn start_of(node: &Node) -> End {
    node.position()
        .map_or(START, |position| (&position.start).into())
}

/// Where a node ends. The end of a quote or a list may stand some empty lines too late.
pub(super) fn end_of(node: &Node) -> End {
    node.position()
        .map_or(START, |position| (&position.end).into())
}

/// The line end at the start of a text: `\r\n`, `\n` or `\r`.
pub(super) fn line_ending(text: &str) -> Option<&str> {
    let length = match text.as_bytes() {
        [b'\r', b'\n', ..] => 2,
        [b'\r' | b'\n', ..] => 1,
        _ => return None,
    };
    Some(&text[..length])
}

/// The line end at the end of a text.
pub(super) fn last_line_ending(text: &str) -> Option<&str> {
    let length = match text.as_bytes() {
        [.., b'\r', b'\n'] => 2,
        [.., b'\r' | b'\n'] => 1,
        _ => return None,
    };
    Some(&text[text.len() - length..])
}

/// The first line of a text, its line end, and the text behind them.
pub(super) fn line_at(text: &str) -> (&str, &str, &str) {
    let Some(at) = text.find(['\r', '\n']) else {
        return (text, "", "");
    };
    let (line, tail) = text.split_at(at);
    let (ending, rest) = tail.split_at(line_ending(tail).map_or(0, str::len));
    (line, ending, rest)
}

/// The line ends of a text.
pub(super) fn line_endings(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let (_, ending, after) = line_at(rest);
        rest = after;
        (!ending.is_empty()).then_some(ending)
    })
}

impl<'a> Source<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self { text }
    }

    /// The Markdown of a node.
    pub(super) fn of(self, node: &Node) -> &'a str {
        self.between(start_of(node).offset, end_of(node).offset)
    }

    /// Whether a block is code marked by its indent.
    pub(super) fn is_indented_code(self, block: &Node) -> bool {
        matches!(block, Node::Code(_)) && self.of(block).starts_with([' ', '\t'])
    }

    /// The blocks from this one on that are one block of such code, split at its empty lines.
    pub(super) fn indented_code_at(self, blocks: &[Node], first: usize) -> &[Node] {
        let mut end = 0;
        let parts = blocks[first..].iter().take_while(|block| {
            let is_part = end == 0 || start_of(block).line > end + 1;
            end = end_of(block).line;
            is_part && self.is_indented_code(block)
        });
        let count = parts.count();
        let alone = count > 1 && ends_container(&blocks[..first], &blocks[first]);
        &blocks[first..first + if alone { 1 } else { count }]
    }

    /// The text from this byte on.
    pub(super) fn from(self, start: usize) -> &'a str {
        self.between(start, self.text.len())
    }

    /// The text between two bytes.
    pub(super) fn between(self, start: usize, end: usize) -> &'a str {
        self.text.get(start..end).unwrap_or_default()
    }

    /// The text from the start of the line this byte stands in.
    pub(super) fn lines_from(self, offset: usize) -> &'a str {
        self.from(self.line_start(offset))
    }

    /// Where the line this byte stands in starts.
    pub(super) fn line_start(self, offset: usize) -> usize {
        let before = self.between(0, offset);
        before.rfind(['\r', '\n']).map_or(0, |at| at + 1)
    }

    /// The line this byte stands in.
    pub(super) fn line_around(self, offset: usize) -> &'a str {
        line_at(self.lines_from(offset)).0
    }

    /// The first line end in the text, which every line end the text does not give is written as.
    pub(super) fn first_line_ending(self) -> &'a str {
        let first = self.text.find(['\r', '\n']);
        first
            .and_then(|at| line_ending(&self.text[at..]))
            .unwrap_or("\n")
    }

    /// The line end of a line whose content ends at this byte.
    pub(super) fn line_ending_after(self, offset: usize) -> Option<&'a str> {
        let rest = self.text.get(offset..)?;
        line_ending(rest.trim_start_matches([' ', '\t']))
    }

    /// The next line end after this byte, with the byte behind it.
    pub(super) fn next_line_ending(self, offset: usize) -> Option<(&'a str, usize)> {
        let rest = self.text.get(offset..)?;
        let at = rest.find(['\r', '\n'])?;
        let ending = line_ending(&rest[at..])?;
        Some((ending, offset + at + ending.len()))
    }

    /// Where the content of a node ends, without the empty lines behind it.
    pub(super) fn content_end(self, node: &Node) -> End {
        let end = end_of(node);
        let content = self.of(node).trim_end_matches([' ', '\t', '\r', '\n']);
        let offset = start_of(node).offset + content.len();
        let empty = line_endings(self.between(offset, end.offset)).count();
        End {
            offset,
            line: end.line.saturating_sub(empty),
        }
    }

    /// Where the marker of a list item ends.
    pub(super) fn marker_end(self, item: &Node) -> End {
        let start = start_of(item);
        let text = self.of(item);
        let indent = text.len() - text.trim_start_matches([' ', '\t']).len();
        End {
            offset: start.offset + indent + self.marker_width(item),
            line: start.line,
        }
    }

    /// How long that marker is.
    pub(super) fn marker_width(self, item: &Node) -> usize {
        let text = self.of(item).trim_start_matches([' ', '\t']);
        text.bytes().take_while(u8::is_ascii_digit).count() + 1
    }
}

/// Whether the first line of a block ends the list or the quote before it. The old library read that line on its own.
pub(super) fn ends_container(before: &[Node], block: &Node) -> bool {
    match before.last() {
        Some(Node::List(_)) => true,
        Some(quote @ Node::Blockquote(_)) => start_of(block).line == end_of(quote).line + 1,
        _ => false,
    }
}
