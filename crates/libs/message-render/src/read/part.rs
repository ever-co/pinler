// SPDX-License-Identifier: Apache-2.0
//! Splits a text where a condition stands around whole paragraphs, and puts marks in the place of everything else that is
//! no Markdown.
//!
//! Markdown never sees a value, a condition or a field. It sees a mark: a number between two characters no text may have.

use ever_pinler_templates_api::Condition;

use super::fault::{Fault, fault};
use super::start::{Start, begins_a_block};
use super::token::{Place, Value};
use super::tree::{Node, When};

/// The two characters around the number of a mark. They belong to no language, and a text that has one is refused.
pub(super) const OPENS: char = '\u{E000}';
pub(super) const CLOSES: char = '\u{E001}';

/// What a mark stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Held {
    Value(Value),
    If(Condition),
    Else,
    End,
}

/// Markdown with marks, and the line of the text each of its lines comes from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Markdown {
    pub text: String,
    pub lines: Vec<usize>,
}

/// A stretch of a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Part {
    Markdown(Markdown),
    /// Paragraphs that show only sometimes.
    When {
        condition: Condition,
        then: Vec<Self>,
        otherwise: Vec<Self>,
    },
}

impl Markdown {
    fn add(&mut self, words: &str, at: Place) {
        if self.lines.is_empty() {
            self.lines.push(at.line);
        }
        let mut line = at.line;
        for letter in words.chars() {
            self.text.push(letter);
            if letter == '\n' {
                line += usize::from(at.moves);
                self.lines.push(line);
            }
        }
    }

    pub(super) fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }
}

/// The stretches of a text, and what its marks stand for.
#[derive(Debug, Default)]
pub(super) struct Splitting {
    pub held: Vec<Held>,
}

impl Splitting {
    pub(super) fn split(&mut self, nodes: Vec<Node>) -> Result<Vec<Part>, Fault> {
        let mut parts = Vec::new();
        let mut open = Markdown::default();
        let mut start = Start::default();
        let mut nodes = nodes.into_iter();
        while let Some(node) = nodes.next() {
            let when = match node {
                Node::When(when) => when,
                Node::Words(..) | Node::Value(..) => {
                    start = start.after(&node)?;
                    self.put(node, &mut open);
                    continue;
                }
            };
            if !stands_alone(&open, &when, nodes.as_slice())? {
                let node = Node::When(when);
                start = start.after(&node)?;
                self.put(node, &mut open);
                continue;
            }
            start = Start::default();
            parts.push(Part::Markdown(std::mem::take(&mut open)));
            parts.push(Part::When {
                condition: when.condition,
                then: self.split(when.then)?,
                otherwise: self.split(when.otherwise)?,
            });
        }
        parts.push(Part::Markdown(open));
        parts.retain(|part| !matches!(part, Part::Markdown(text) if text.is_blank()));
        Ok(parts)
    }

    fn put(&mut self, node: Node, open: &mut Markdown) {
        match node {
            Node::Words(words, at) => open.add(&words, at),
            Node::Value(value, at) => self.mark(Held::Value(value), at, open),
            Node::When(when) => {
                let at = when.at;
                self.mark(Held::If(when.condition), at, open);
                for node in when.then {
                    self.put(node, open);
                }
                self.mark(Held::Else, at, open);
                for node in when.otherwise {
                    self.put(node, open);
                }
                self.mark(Held::End, at, open);
            }
        }
    }

    fn mark(&mut self, held: Held, at: Place, open: &mut Markdown) {
        let number = self.held.len();
        self.held.push(held);
        open.add(&format!("{OPENS}{number}{CLOSES}"), at);
    }
}

/// Whether a condition stands around whole paragraphs, and not inside one.
fn stands_alone(before: &Markdown, when: &When, after: &[Node]) -> Result<bool, Fault> {
    let branches = [&when.then, &when.otherwise];
    let mut branches_with_text = branches.iter().filter(|branch| !branch.is_empty());
    let begins = Edge::of_end(&before.text).meets(first_edge(&when.then));
    let after = first_edge(after);
    let ends = branches_with_text.all(|branch| last_edge(branch).meets(after));
    let words = branches.map(|branch| flat(branch));
    let has_paragraphs = words.iter().any(|words| has_an_empty_line(words));
    let is_more_than_words = words.iter().any(|words| is_no_paragraph(words));
    if begins && ends {
        return Ok(has_paragraphs || is_more_than_words);
    }
    if has_paragraphs {
        let sentence = "has a condition around more than one paragraph, so it must begin and end between two paragraphs";
        return Err(fault(when.at.line, sentence));
    }
    Ok(false)
}

/// What stands at one end of a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge {
    /// Nothing: the text begins or ends there.
    Nothing,
    /// So many new lines, and then words.
    NewLines(usize),
}

impl Edge {
    fn of_end(text: &str) -> Self {
        Self::of(text.chars().rev())
    }

    fn of(letters: impl Iterator<Item = char>) -> Self {
        let mut lines = 0;
        for letter in letters {
            if !letter.is_whitespace() {
                return Self::NewLines(lines);
            }
            lines += usize::from(letter == '\n');
        }
        Self::Nothing
    }

    /// Whether an empty line, or nothing at all, stands where these two come together.
    const fn meets(self, other: Self) -> bool {
        match (self, other) {
            (Self::NewLines(before), Self::NewLines(after)) => before + after >= 2,
            _ => true,
        }
    }
}

fn first_edge(nodes: &[Node]) -> Edge {
    let mut lines = 0;
    for node in nodes {
        let edge = match node {
            Node::Words(words, _) => Edge::of(words.chars()),
            Node::Value(..) => Edge::NewLines(0),
            Node::When(when) => first_edge(&when.then),
        };
        match (edge, node) {
            (Edge::NewLines(more), _) => return Edge::NewLines(lines + more),
            (Edge::Nothing, Node::Words(words, _)) => lines += words.matches('\n').count(),
            (Edge::Nothing, _) => {}
        }
    }
    Edge::Nothing
}

fn last_edge(nodes: &[Node]) -> Edge {
    let mut lines = 0;
    for node in nodes.iter().rev() {
        let edge = match node {
            Node::Words(words, _) => Edge::of_end(words),
            Node::Value(..) => Edge::NewLines(0),
            Node::When(when) if when.otherwise.is_empty() => last_edge(&when.then),
            Node::When(when) => last_edge(&when.otherwise),
        };
        match (edge, node) {
            (Edge::NewLines(more), _) => return Edge::NewLines(lines + more),
            (Edge::Nothing, Node::Words(words, _)) => lines += words.matches('\n').count(),
            (Edge::Nothing, _) => {}
        }
    }
    Edge::Nothing
}

/// The words of nodes, with a letter in the place of each value.
fn flat(nodes: &[Node]) -> String {
    let words = nodes.iter().map(|node| match node {
        Node::Words(words, _) => words.clone(),
        Node::Value(..) => "x".to_owned(),
        Node::When(when) => flat(&when.then) + &flat(&when.otherwise),
    });
    words.collect()
}

fn has_an_empty_line(text: &str) -> bool {
    let pieces: Vec<&str> = text.split('\n').collect();
    // The first and the last piece share their line with what stands around them.
    let lines = pieces.get(1..pieces.len() - 1).unwrap_or_default();
    lines.iter().any(|line| line.trim().is_empty())
}

/// Whether the text of a branch asks for blocks of its own: it stands on lines of its own, or begins with a sign that
/// only counts at the start of a line.
fn is_no_paragraph(text: &str) -> bool {
    let on_its_own_lines = text.starts_with('\n') || text.ends_with('\n');
    let first = text.trim_start().split('\n').next().unwrap_or_default();
    on_its_own_lines || begins_a_block(first)
}
