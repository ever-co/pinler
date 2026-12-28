// SPDX-License-Identifier: Apache-2.0
//! How MDX reads a text: where it can start a block, and where a brace or `<` is code of its own.

use std::collections::HashSet;

use markdown::ParseOptions;
use markdown::mdast::Node;

use super::given::GivenText;
use super::reading::{Reader, marked};
use super::source::{Source, end_of, line_at, start_of};
use crate::work::Work;

/// Marks a line as text. Only places are read from the tree, so the text can hold it too.
const SPACE: char = '\u{2003}';

/// MDX has no HTML, no addresses in angle brackets and no code marked by its indent.
fn as_mdx_reads(mut options: ParseOptions) -> ParseOptions {
    options.constructs.autolink = false;
    options.constructs.code_indented = false;
    options.constructs.html_flow = false;
    options.constructs.html_text = false;
    options
}

/// Reads a text the way MDX does.
fn read(markdown: &str, options: ParseOptions, work: &Work) -> Option<(GivenText, Node)> {
    let reader = Reader::new(as_mdx_reads(options), work);
    marked(markdown.to_owned(), &reader, Some(SPACE))
}

/// The lines that are part of a block that began above them, counted from 1: all lines of fenced code, and every line of
/// a paragraph or a heading but its first.
fn lines_in_blocks(markdown: &str, options: ParseOptions, work: &Work) -> HashSet<usize> {
    let mut inside = HashSet::new();
    let Some((given, root)) = read(markdown, options, work) else {
        return inside;
    };
    let lines: Vec<(&str, bool)> = given.lines().collect();
    let mut waiting = vec![root];
    while let Some(mut node) = waiting.pop() {
        let (first, last) = (start_of(&node).line, last_line(&node));
        match node {
            Node::Code(_) => inside.extend(first..=last),
            Node::Paragraph(_) | Node::Heading(_) => {
                let above = lines[first - 1..].iter();
                let more = above
                    .take_while(|(line, _)| !starts_component(line))
                    .count();
                inside.extend(first + 1..=last.min(first + more));
            }
            _ => {}
        }
        if let Some(children) = node.children_mut() {
            waiting.append(children);
        }
    }
    let numbers = (1..).zip(lines).filter(|(_, (_, added))| !added);
    let numbers = numbers
        .enumerate()
        .filter(|(_, (number, _))| inside.contains(number));
    numbers.map(|(index, _)| index + 1).collect()
}

/// The last line that holds a part of a block. Open code in a list ends at the start of the line behind the list.
fn last_line(block: &Node) -> usize {
    let end = block.position().map(|position| &position.end);
    end.map_or(0, |end| end.line - usize::from(end.column == 1))
}

/// A component or an expression on a line of its own is no text, so a block can start right behind it.
fn starts_component(line: &str) -> bool {
    let is_marker = |one: char| one.is_ascii_digit() || " \t>-+*.)\u{2003}".contains(one);
    let mut text = line.trim_start_matches(is_marker);
    while let Some(note) = behind_note_marker(text) {
        text = note.trim_start_matches(is_marker);
    }
    text.starts_with(['<', '{'])
}

/// The text behind the marker of a note.
fn behind_note_marker(text: &str) -> Option<&str> {
    let label = text.strip_prefix("[^")?;
    let mut escaped = false;
    let end = label.find(|one| {
        let ends = one == ']' && !escaped;
        escaped = one == '\\' && !escaped;
        ends
    })?;
    label[end + 1..].strip_prefix(':')
}

/// Writes a text again with every line changed that stands where a block can start. A line this gives None for stays.
///
/// A site can read MDX with the extensions of GitHub or without them, so both readings count.
pub(crate) fn with_block_starts(
    markdown: &str,
    changed: impl Fn(&str) -> Option<String>,
    work: &Work,
) -> String {
    let with_extensions = lines_in_blocks(markdown, ParseOptions::gfm(), work);
    let without = lines_in_blocks(markdown, ParseOptions::default(), work);
    let mut written = String::with_capacity(markdown.len());
    let mut rest = markdown;
    let mut number = 1;
    while !rest.is_empty() {
        let (line, ending, after) = line_at(rest);
        let inside = with_extensions.contains(&number) && without.contains(&number);
        let new = changed(line).filter(|_| !inside);
        written.push_str(new.as_deref().unwrap_or(line));
        written.push_str(ending);
        rest = after;
        number += 1;
    }
    written
}

/// How MDX reads a byte of a text.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    /// As text.
    Text,
    /// As the text right behind an address without marks around it.
    BehindAddress,
    /// As code between backticks, in which an expression or a component can still start a line.
    CodeInText,
    /// As a block of code or an address, in which none can start.
    Closed,
}

/// How MDX reads the braces and `<` of a text.
///
/// A site can read MDX with the extensions of GitHub or without them, so a mark that is code in only one of the two
/// readings counts.
pub(crate) struct MdxMarks<'a> {
    markdown: &'a str,
    readings: [Vec<Part>; 2],
}

impl<'a> MdxMarks<'a> {
    pub(crate) fn new(markdown: &'a str, work: &Work) -> Self {
        let readings = [
            parts(markdown, ParseOptions::default(), work),
            parts(markdown, ParseOptions::gfm(), work),
        ];
        Self { markdown, readings }
    }

    /// Whether MDX reads a brace or `<` at this byte as code of its own when it stands there bare. One that starts a
    /// line ends the paragraph above it, and with it code between backticks.
    pub(crate) fn reads(&self, at: usize) -> bool {
        self.readings.iter().any(|parts| match parts[at] {
            Part::Text | Part::BehindAddress => true,
            Part::CodeInText => self.starts_line(at),
            Part::Closed => false,
        })
    }

    /// Whether an address without marks around it ends right before this byte. It takes a backslash in, so that one
    /// escapes nothing.
    pub(crate) fn ends_address(&self, at: usize) -> bool {
        let mut readings = self.readings.iter();
        readings.any(|parts| parts[at] == Part::BehindAddress)
    }

    fn starts_line(&self, at: usize) -> bool {
        let before = self.markdown[..at].trim_end_matches([' ', '\t', '>']);
        before.is_empty() || before.ends_with(['\r', '\n'])
    }
}

/// How each byte of a text is read. A text that cannot be read counts as text without any code.
fn parts(markdown: &str, options: ParseOptions, work: &Work) -> Vec<Part> {
    let Some((given, root)) = read(markdown, options, work) else {
        return vec![Part::Text; markdown.len()];
    };
    let source = Source::new(&given.text);
    let mut parts = vec![Part::Text; given.text.len()];
    let mut waiting = vec![root];
    while let Some(mut node) = waiting.pop() {
        let range = start_of(&node).offset..end_of(&node).offset;
        match node {
            Node::Code(_) => parts[range].fill(Part::Closed),
            Node::InlineCode(_) => parts[range].fill(Part::CodeInText),
            Node::Link(_) if !source.of(&node).starts_with('[') => {
                let behind = parts.get_mut(range.end);
                if let Some(behind) = behind.filter(|part| **part == Part::Text) {
                    *behind = Part::BehindAddress;
                }
                parts[range].fill(Part::Closed);
            }
            _ => {}
        }
        if let Some(children) = node.children_mut() {
            waiting.append(children);
        }
    }
    given.of_original(&parts)
}
