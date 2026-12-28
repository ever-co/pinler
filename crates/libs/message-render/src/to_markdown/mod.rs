// SPDX-License-Identifier: Apache-2.0
//! Writes blocks as Markdown, so that [`read`](crate::read()) makes the same blocks of it again.
//!
//! What this writes is read again before anybody gets it. Where the usual signs would say something else, the words stand
//! between quotes, which are never a sign. So a rule of Markdown that nobody thought of here costs a few quotes and never
//! changes a text.

mod line;

use ever_pinler_templates_api::{
    Block, Condition, Content, HeadingSize, Line, MARKDOWN_LENGTH, PersonalPlace, TemplateText,
    Written,
};

use self::line::{Care, address, cell, in_one_line, paragraph, paragraph_alone, plain, step};
use crate::read::{Parts, made};
use crate::tidy::tidy;

/// A text that has no form in Markdown: it is too long for it, or one paragraph changes its look hundreds of times.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoMarkdown;

impl std::fmt::Display for NoMarkdown {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("This text is too long for Markdown. Change it in blocks.")
    }
}

impl std::error::Error for NoMarkdown {}

/// The same text in Markdown. Read again, it is the same text, with pieces of one look joined as [`tidy`] does.
///
/// It has one form: a list begins with `-`, a button is a line with `:::`, and blocks beside each other that show under the
/// same condition stand under one `{% if %}`.
pub fn to_markdown(text: &TemplateText) -> Result<Written, NoMarkdown> {
    let text = tidy(text.clone());
    let subject = plain(&text.subject);
    let preview = plain(&text.preview);
    let is_same = |body: &String| {
        let is_short = body.encode_utf16().count() <= MARKDOWN_LENGTH;
        let read = || made(&subject, &preview, body, &Parts::new());
        is_short && read().is_ok_and(|(read, _)| read == text)
    };
    // Each block is looked at alone only when something was wrong.
    let body = [false, true]
        .into_iter()
        .map(|looks_twice| Writing { looks_twice }.blocks(&text.body.blocks))
        .find(is_same)
        .ok_or(NoMarkdown)?;
    Ok(Written::Markdown {
        subject,
        preview,
        body,
    })
}

struct Writing {
    /// Whether each block is read again by itself, to write it another way when that is not the same block.
    looks_twice: bool,
}

impl Writing {
    fn blocks(&self, blocks: &[Block]) -> String {
        let mut written = String::new();
        let mut rest = blocks;
        while let Some(first) = rest.first() {
            let (alike, after) = alike(rest, first.when.as_ref());
            rest = after;
            separate(&mut written);
            let words = self.beside_each_other(alike);
            let Some(when) = &first.when else {
                written.push_str(&words);
                continue;
            };
            written.push_str(&[&step("if", Some(when)), "\n", &words, "\n"].concat());
            let other = rest.first().and_then(|next| next.when.as_ref());
            if let Some(other) = other.filter(|other| is_opposite(when, other)) {
                let (alike, after) = self::alike(rest, Some(other));
                rest = after;
                let words = self.beside_each_other(alike);
                written.push_str(&[&step("else", None), "\n", &words, "\n"].concat());
            }
            written.push_str(&step("endif", None));
        }
        written
    }

    fn beside_each_other(&self, blocks: &[Block]) -> String {
        let mut written = String::new();
        let mut before: Option<(&Content, bool)> = None;
        for Block { content, .. } in blocks {
            // Two lists beside each other are two only when their signs differ.
            let has_other_sign =
                before.is_some_and(|(before, is_other)| !is_other && are_lists(before, content));
            separate(&mut written);
            written.push_str(&self.content(content, has_other_sign));
            before = Some((content, has_other_sign));
        }
        written
    }

    fn content(&self, content: &Content, has_other_sign: bool) -> String {
        let usual = self.written(content, Care::Usual, has_other_sign);
        // The blocks inside columns were looked at one by one.
        let is_done = !self.looks_twice || matches!(content, Content::Columns { .. });
        if is_done || is_read_as(&usual, content) {
            return usual;
        }
        self.written(content, Care::Quoted, has_other_sign)
    }

    fn written(&self, content: &Content, care: Care, has_other_sign: bool) -> String {
        match content {
            Content::Heading { size, line } => heading(*size, line, care),
            Content::Text { line } => paragraph_alone(line, care),
            Content::Quote { line } => {
                format!("> {}", paragraph(line, care).replace('\n', "\n> "))
            }
            Content::List { numbered, items } => list(*numbered, items, care, has_other_sign),
            Content::Button { line, to } => {
                let button = format!("::: button {} | ", address(to, &['|']));
                format!("{button}{}", in_one_line(line, care))
                    .trim_end()
                    .to_owned()
            }
            Content::Picture { picture, words, to } => {
                let picture = format!("::: picture {picture}");
                match to {
                    Some(to) => format!("{picture} | {} | {}", cell(words), address(to, &['|'])),
                    None if words.is_empty() => picture,
                    None => format!("{picture} | {}", cell(words)),
                }
            }
            Content::Line => "---".to_owned(),
            Content::Space { height } => format!("::: space {height}"),
            Content::Columns { columns } => {
                let columns = columns.iter().map(|column| match self.blocks(column) {
                    words if words.is_empty() => words,
                    words => format!("{words}\n"),
                });
                let columns: Vec<String> = columns.collect();
                format!("::: columns\n{}::: end", columns.join("::: next\n"))
            }
            Content::Personal(place) => personal(place, care),
        }
    }
}

/// Whether this text is this one block.
fn is_read_as(written: &str, content: &Content) -> bool {
    made("", "", written, &Parts::new()).is_ok_and(|(read, _)| {
        matches!(read.body.blocks.as_slice(), [Block { when: None, content: read }] if read == content)
    })
}

/// The blocks at the beginning that show under this condition, and the others.
fn alike<'a>(blocks: &'a [Block], when: Option<&Condition>) -> (&'a [Block], &'a [Block]) {
    let is_another = |block: &Block| block.when.as_ref() != when;
    let end = blocks.iter().position(is_another);
    blocks.split_at(end.unwrap_or(blocks.len()))
}

/// Whether the second is met whenever the first is not.
fn is_opposite(one: &Condition, other: &Condition) -> bool {
    match (one, other) {
        (Condition::Known(one), Condition::NotKnown(other))
        | (Condition::NotKnown(one), Condition::Known(other)) => one == other,
        _ => false,
    }
}

/// Whether both are lists of the same kind.
fn are_lists(one: &Content, other: &Content) -> bool {
    let kind = |content: &Content| match content {
        Content::List { numbered, .. } => Some(*numbered),
        _ => None,
    };
    kind(one).is_some() && kind(one) == kind(other)
}

fn separate(written: &mut String) {
    if !written.is_empty() {
        written.push_str("\n\n");
    }
}

fn heading(size: HeadingSize, line: &Line, care: Care) -> String {
    let sign = match size {
        HeadingSize::Large => "#",
        HeadingSize::Small => "##",
    };
    let mut words = in_one_line(line, care);
    // One at the end would belong to the sign of the heading.
    if words.ends_with('#') {
        words.pop();
        words.push_str("\\#");
    }
    format!("{sign} {words}").trim_end().to_owned()
}

fn list(is_numbered: bool, items: &[Line], care: Care, has_other_sign: bool) -> String {
    let items = items.iter().enumerate().map(|(index, item)| {
        let sign = match (is_numbered, has_other_sign) {
            (true, false) => format!("{}.", index + 1),
            (true, true) => format!("{})", index + 1),
            (false, false) => "-".to_owned(),
            (false, true) => "*".to_owned(),
        };
        if item.is_empty() {
            return sign;
        }
        let indent = format!("\n{}", " ".repeat(sign.len() + 1));
        let words = paragraph(item, care).replace('\n', &indent);
        format!("{sign} {words}")
    });
    items.collect::<Vec<_>>().join("\n")
}

fn personal(place: &PersonalPlace, care: Care) -> String {
    let PersonalPlace {
        place,
        about,
        sentences,
        otherwise,
    } = place;
    let mut written = format!("::: personal {place} | {} | {sentences}\n", cell(about));
    if !otherwise.is_empty() {
        written.push_str(&paragraph_alone(otherwise, care));
        written.push('\n');
    }
    written.push_str("::: end");
    written
}
