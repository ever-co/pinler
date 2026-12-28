// SPDX-License-Identifier: Apache-2.0
//! Reads Markdown with marks into blocks.

use std::panic::{AssertUnwindSafe, catch_unwind};

use ever_pinler_templates_api::{Content, HeadingSize, Line};
use markdown::mdast::{self, List, Node};
use markdown::{Constructs, ParseOptions, to_mdast};

use super::fault::{Fault, fault};
use super::line::Lines;
use super::part::{CLOSES, Held, Markdown, OPENS};

/// How many quotes and lists a line may open. Blocks allow one, and the reader never gets a text that opens thousands.
const MAX_INSIDE: usize = 8;

/// How many signs one paragraph may have: those for bold, italic and links, and the marks of fields and conditions.
const MAX_SIGNS: usize = 1_000;

/// How many lines and signs a text may have with its parts. The reader goes again and again over all it found, and would
/// take most of a minute for a text of 100,000 lines. Nobody writes the 200 blocks of a message in as many as these.
const MAX_IN_ALL: usize = 5_000;

/// The blocks of a stretch of text, each with its line. What is wrong is noted, and reading goes on. `in_all` counts the
/// lines and signs of all the stretches so far.
pub(super) fn contents_of(
    text: &Markdown,
    held: &[Held],
    in_all: &mut usize,
    faults: &mut Vec<Fault>,
) -> Vec<(Content, usize)> {
    let mut reading = Reading {
        lines: Lines::new(text, held),
        found: Vec::new(),
    };
    faults.extend(tables_in(text));
    match tree_of(text, in_all, &options()) {
        Ok(children) => children.iter().for_each(|node| reading.block(node)),
        Err(wrong) => faults.push(wrong),
    }
    faults.append(&mut reading.lines.faults);
    reading.found
}

/// The pieces of a text that is one paragraph, whatever sign it begins with: what stands on a button.
pub(super) fn words_of(text: &Markdown, in_all: &mut usize, lines: &mut Lines<'_>) -> Line {
    let number = text.lines.first().copied().unwrap_or(1);
    let words = ParseOptions {
        constructs: Constructs {
            block_quote: false,
            code_fenced: false,
            code_indented: false,
            definition: false,
            heading_atx: false,
            heading_setext: false,
            html_flow: false,
            list_item: false,
            thematic_break: false,
            ..Constructs::default()
        },
        ..ParseOptions::default()
    };
    match tree_of(text, in_all, &words) {
        Ok(children) => match children.as_slice() {
            [] => Line::new(),
            [Node::Paragraph(paragraph)] => lines.of(&paragraph.children, number),
            _ => {
                lines.note(number, "must have one line of words there");
                Line::new()
            }
        },
        Err(wrong) => {
            lines.faults.push(wrong);
            Line::new()
        }
    }
}

fn tree_of(
    text: &Markdown,
    in_all: &mut usize,
    options: &ParseOptions,
) -> Result<Vec<Node>, Fault> {
    if *in_all > MAX_IN_ALL {
        // A stretch before this one said so.
        return Ok(Vec::new());
    }
    let first = text.lines.first().copied().unwrap_or(1);
    let mut signs = 0;
    for (line, number) in text.text.split('\n').zip(&text.lines) {
        let opened = opened_in(line);
        if opened > MAX_INSIDE {
            let sentence = "has too many lists or quotes inside each other";
            return Err(fault(*number, sentence));
        }
        let is_sign = ['*', '_', '[', ']', '<', '`', OPENS];
        let in_line = line.matches(is_sign).count();
        signs += in_line;
        if signs > MAX_SIGNS {
            return Err(fault(*number, "has too many signs in one paragraph"));
        }
        *in_all += 1 + opened + in_line;
        if *in_all > MAX_IN_ALL {
            let sentence =
                format!("makes the text too large: at most {MAX_IN_ALL} lines and signs in all.");
            return Err(fault(*number, sentence));
        }
        if names_a_mark(line) {
            return Err(fault(*number, "holds a character that cannot be shown"));
        }
        if line.trim().is_empty() {
            signs = 0;
        }
    }
    // The reader stops at a few texts nobody writes. Such a text is refused like any other it cannot read.
    let read = catch_unwind(AssertUnwindSafe(|| to_mdast(&text.text, options)));
    match read {
        Ok(Ok(Node::Root(root))) => Ok(root.children),
        _ => Err(fault(first, "cannot be read as Markdown from here on")),
    }
}

/// Every table of a text. They are found here and not by the reader, which takes minutes for a text full of them.
fn tables_in(text: &Markdown) -> impl Iterator<Item = Fault> {
    let lines = text.text.split('\n').zip(&text.lines);
    let below = text.text.split('\n').skip(1);
    let tables = lines.zip(below).filter(|((head, _), line)| {
        let has_words = !head.trim().is_empty();
        has_words && is_below_a_head(line)
    });
    tables.map(|((_, number), _)| fault(*number, "holds a table. Take it out, or use columns."))
}

/// Whether a line is the one that parts the head of a table from its rows, as in `|---|:-:|`.
fn is_below_a_head(line: &str) -> bool {
    let line = line.trim_start_matches([' ', '\t', '>']);
    let is_drawn = line.contains('|') && line.contains('-');
    is_drawn && line.chars().all(|letter| "|-: \t\r".contains(letter))
}

/// Whether a character is written by its number, as in `&#xE000;`, and is one of the two around a mark. Markdown would put
/// the character there, and what stands behind it would be read as the number of a mark.
fn names_a_mark(line: &str) -> bool {
    line.match_indices("&#").any(|(at, sign)| {
        let number = &line[at + sign.len()..];
        let hex = number.strip_prefix(['x', 'X']);
        let (digits, base) = hex.map_or((number, 10), |digits| (digits, 16));
        let end = digits.find(|letter: char| !letter.is_digit(base));
        let digits = &digits[..end.unwrap_or(digits.len())];
        let letter = u32::from_str_radix(digits, base).ok();
        letter.is_some_and(|letter| [OPENS, CLOSES].map(u32::from).contains(&letter))
    })
}

/// How many quotes and lists a line opens at its beginning.
fn opened_in(line: &str) -> usize {
    let mut opened = 0;
    let mut rest = line.trim_start();
    while let Some(after) = after_a_sign(rest) {
        opened += 1;
        rest = after.trim_start();
    }
    opened
}

fn after_a_sign(text: &str) -> Option<&str> {
    let digits = text.trim_start_matches(|letter: char| letter.is_ascii_digit());
    if digits.len() < text.len() {
        return digits.strip_prefix(['.', ')']);
    }
    text.strip_prefix(['>', '-', '*', '+'])
}

/// What the product knows of Markdown, and what it has to see to refuse it. A line of dashes under words stays a line across:
/// the footers of our texts begin with one.
fn options() -> ParseOptions {
    ParseOptions {
        constructs: Constructs {
            code_indented: false,
            heading_setext: false,
            gfm_footnote_definition: true,
            gfm_label_start_footnote: true,
            ..Constructs::default()
        },
        ..ParseOptions::default()
    }
}

struct Reading<'a> {
    lines: Lines<'a>,
    found: Vec<(Content, usize)>,
}

impl Reading<'_> {
    fn block(&mut self, node: &Node) {
        let line = self.lines.number_of(node);
        let content = match node {
            Node::Heading(heading) => Some(Content::Heading {
                size: if heading.depth == 1 {
                    HeadingSize::Large
                } else {
                    HeadingSize::Small
                },
                line: self.lines.of(&heading.children, line),
            }),
            Node::Paragraph(paragraph) => Some(self.paragraph(&paragraph.children, line)),
            Node::ThematicBreak(_) => Some(Content::Line),
            Node::List(list) => Some(self.list(list, line)),
            Node::Blockquote(quote) => return self.quote(quote),
            _ => {
                self.lines.refuse(node);
                None
            }
        };
        self.found.extend(content.map(|content| (content, line)));
    }

    /// A paragraph that is one link and nothing else is a button.
    fn paragraph(&mut self, children: &[Node], line: usize) -> Content {
        if let [Node::Link(link)] = children {
            let to = self.lines.link_to(&link.url, link.title.as_ref(), line);
            let line = self.lines.of(&link.children, line);
            return to.map_or(Content::Line, |to| Content::Button { line, to });
        }
        let line = self.lines.of(children, line);
        Content::Text { line }
    }

    fn list(&mut self, list: &List, line: usize) -> Content {
        if list.start.is_some_and(|start| start != 1) {
            self.lines.note(line, "must begin to count its list at 1");
        }
        let items = list.children.iter().map(|item| self.item(item));
        Content::List {
            numbered: list.ordered,
            items: items.collect(),
        }
    }

    fn item(&mut self, item: &Node) -> Line {
        let line = self.lines.number_of(item);
        let children = item.children().map_or(&[][..], Vec::as_slice);
        match children {
            [] => Line::new(),
            [Node::Paragraph(paragraph)] => self.lines.of(&paragraph.children, line),
            [Node::Paragraph(_), Node::List(_), ..] => {
                self.lines
                    .note(line, "holds a list inside a list. Take it out.");
                Line::new()
            }
            _ => {
                let sentence = "must have one paragraph in each item of its list";
                self.lines.note(line, sentence);
                Line::new()
            }
        }
    }

    /// Each paragraph of a quote becomes one of its own.
    fn quote(&mut self, quote: &mdast::Blockquote) {
        for child in &quote.children {
            let line = self.lines.number_of(child);
            if let Node::Paragraph(paragraph) = child {
                let words = self.lines.of(&paragraph.children, line);
                self.found.push((Content::Quote { line: words }, line));
            } else {
                self.lines
                    .note(line, "must have only paragraphs in its quote");
            }
        }
    }
}
