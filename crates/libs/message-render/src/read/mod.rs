// SPDX-License-Identifier: Apache-2.0
//! Makes the blocks of a text, however it was written.

mod fault;
mod fence;
mod line;
mod making;
mod markdown;
mod part;
mod start;
mod token;
mod tree;

use std::collections::BTreeMap;

use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_templates_api::{
    Block, Blocks, Line, MARKDOWN_LENGTH, MARKDOWN_LINE_LENGTH, Piece, Style, TemplateText, Words,
    Written, check_template,
};

use self::fault::{Fault, fault};
use self::making::{Making, Places};
use self::part::Splitting;
use self::token::{Place, Tokens};
use self::tree::{Node, tree_of};
use crate::tidy;

/// How many places a refusal names. Whoever has more to repair reads the others in the next one.
const MAX_WRONG: usize = 100;

/// Texts that others take in with `{% include "name" %}`, by their names.
pub type Parts = BTreeMap<String, String>;

/// The blocks of a text, or the refusal with every place that is wrong. A place in Markdown is named by its line, as in
/// `body.lines.12`. Whether the fields exist is asked where they are known.
///
/// Text in Markdown has headings in two sizes, paragraphs with bold, italic and links, lists, quotes and lines across. A
/// paragraph that is one link is a button, and a new line in a paragraph is one for the reader too. A line that begins
/// with `:::` stands for what Markdown has no sign for. Whatever has no block is refused and never dropped.
pub fn read(written: &Written, parts: &Parts) -> Result<TemplateText, Problem> {
    read_and(written, parts, TemplateText::check)
}

/// The same for a text somebody is still writing. What is missing in it is not wrong yet.
pub fn read_draft(written: &Written, parts: &Parts) -> Result<TemplateText, Problem> {
    read_and(written, parts, TemplateText::check_draft)
}

/// The same with another question about the text, such as whether the fields it names exist. A place the answer names in the
/// blocks becomes the line it was written on.
pub fn read_and(
    written: &Written,
    parts: &Parts,
    check: impl FnOnce(&TemplateText) -> Result<(), Problem>,
) -> Result<TemplateText, Problem> {
    let (text, places) = match written {
        Written::Blocks(text) => {
            check(text)?;
            return Ok(text.clone());
        }
        Written::Markdown {
            subject,
            preview,
            body,
        } => made(subject, preview, body, parts)?,
    };
    match check(&text) {
        Ok(()) => Ok(text),
        Err(refused) => Err(with_lines(refused, &places)),
    }
}

/// The blocks the signs of a text say, whatever stands in them.
pub(crate) fn made(
    subject: &str,
    preview: &str,
    body: &str,
    parts: &Parts,
) -> Result<(TemplateText, Places), Problem> {
    let mut wrong = Vec::new();
    let mut plain = |path: &str, text: &str| {
        plain_line(text, parts).unwrap_or_else(|found| {
            wrong.push(problem(path.to_owned(), found.sentence));
            Line::new()
        })
    };
    let subject = plain("subject", subject);
    let preview = plain("preview", preview);
    let (blocks, places) = blocks_of(body, parts).unwrap_or_else(|faults| {
        let faults = faults.into_iter();
        wrong.extend(faults.map(|found| problem(place_of(found.line), found.sentence)));
        (Vec::new(), Places::new())
    });
    wrong.truncate(MAX_WRONG);
    if !wrong.is_empty() {
        return Err(check_template(wrong));
    }
    let body = Blocks::new(blocks);
    let text = TemplateText {
        subject,
        preview,
        body,
    };
    Ok((text, places))
}

fn problem(path: String, message: String) -> FieldProblem {
    FieldProblem { path, message }
}

fn place_of(line: usize) -> String {
    format!("body.lines.{line}")
}

/// A refusal of the blocks, with the lines they were written on.
fn with_lines(mut refused: Problem, places: &Places) -> Problem {
    for error in &mut refused.errors {
        if !error.path.starts_with("blocks") {
            continue;
        }
        let line = places.iter().find(|(place, _)| *place == error.path);
        error.path = line.map_or_else(|| "body".to_owned(), |(_, line)| place_of(*line));
    }
    // Two branches of one condition may break the same rule on the same line.
    refused.errors.dedup();
    refused
}

/// Takes a text apart. The parts it takes in are together no longer than `most`.
fn nodes_of(text: &str, parts: &Parts, most: usize) -> Result<Vec<Node>, Fault> {
    let begin = Place {
        line: 1,
        moves: true,
    };
    let mut tokens = Tokens::new(parts, most);
    tokens.read(text, begin)?;
    tree_of(tokens.found)
}

/// A subject or a preview: words, fields and conditions. Nothing in it is a sign of Markdown.
fn plain_line(text: &str, parts: &Parts) -> Result<Line, Fault> {
    let most = MARKDOWN_LINE_LENGTH;
    let length = text.encode_utf16().count();
    if length > most {
        let sentence = format!("This text is too long: {length} of {most} characters.");
        return Err(fault(1, sentence));
    }
    let nodes = nodes_of(text, parts, most)?;
    let mut line = nodes.into_iter().map(plain_piece).collect();
    tidy::line(&mut line);
    Ok(line)
}

fn plain_piece(node: Node) -> Piece {
    match node {
        Node::Words(text, _) => Piece::Words(Words {
            text,
            style: Style::default(),
        }),
        Node::Value(value, _) => line::piece_of(&value, &Style::default()),
        Node::When(when) => Piece::When {
            condition: when.condition,
            then: when.then.into_iter().map(plain_piece).collect(),
            otherwise: when.otherwise.into_iter().map(plain_piece).collect(),
        },
    }
}

/// The blocks of a text in Markdown, and the line of each.
fn blocks_of(body: &str, parts: &Parts) -> Result<(Vec<Block>, Places), Vec<Fault>> {
    let length = body.encode_utf16().count();
    if length > MARKDOWN_LENGTH {
        let sentence =
            format!("makes the text too long: {length} of {MARKDOWN_LENGTH} characters.");
        return Err(vec![fault(1, sentence)]);
    }
    let nodes = nodes_of(body, parts, MARKDOWN_LENGTH).map_err(|found| vec![found])?;
    let mut splitting = Splitting::default();
    let stretches = splitting.split(nodes).map_err(|found| vec![found])?;
    Making::new(splitting.held).all(stretches)
}
