// SPDX-License-Identifier: Apache-2.0
//! A text as somebody reads it: plain words, with an example in the place of each field.

use ever_pinler_templates_api::{
    Block, Condition, Content, FieldName, Line, LinkTo, Piece, Style, TemplateText, WAY_OUT,
    WhenEmpty,
};

use crate::fields::example;

/// Stands for a value among the words that somebody typed, so that the words beside it do not become one phrase.
pub(super) const VALUE: char = '\u{fffc}';

/// A paragraph, a heading, an item of a list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Said {
    /// Where it stands, such as `subject` or `blocks.3`.
    pub(super) place: String,
    /// What somebody reads whose values are all known.
    pub(super) read: String,
    /// Every word that somebody typed there, also those that only some people read. No value and no example.
    pub(super) typed: String,
}

/// Something in a text that a rule looks at by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Part {
    /// A field in the words. `is_safe`: whoever has no value for it reads other words, or does not get here.
    Field {
        name: FieldName,
        is_safe: bool,
    },
    /// A field that decides something or stands in the address of a link.
    Asked(FieldName),
    Link {
        label: String,
        to: LinkTo,
    },
    Button {
        label: String,
        to: LinkTo,
    },
    /// A picture and what it shows, in words.
    Picture(String),
}

/// A text laid out for the rules.
#[derive(Debug, Default)]
pub(super) struct Reading {
    pub(super) subject: Said,
    pub(super) preview: Said,
    /// The lines of the text itself.
    pub(super) lines: Vec<Said>,
    /// Each with its place.
    pub(super) parts: Vec<(String, Part)>,
}

impl Reading {
    pub(super) fn of(text: &TemplateText) -> Self {
        let mut walk = Walk::default();
        let subject = walk.line(&text.subject, "subject");
        let preview = walk.line(&text.preview, "preview");
        walk.blocks(&text.body.blocks, "blocks");
        Self {
            subject,
            preview,
            lines: walk.lines,
            parts: walk.parts,
        }
    }

    /// The subject, the preview and every line of the text.
    pub(super) fn all(&self) -> impl Iterator<Item = &Said> {
        [&self.subject, &self.preview]
            .into_iter()
            .chain(&self.lines)
    }
}

#[derive(Default)]
struct Walk {
    lines: Vec<Said>,
    parts: Vec<(String, Part)>,
    /// The fields whose value is known where the walk is.
    known: Vec<FieldName>,
    /// How many conditions around it leave out whoever has all values.
    unread: usize,
}

impl Walk {
    fn blocks(&mut self, blocks: &[Block], path: &str) {
        for (index, block) in blocks.iter().enumerate() {
            let place = format!("{path}.{}", index + 1);
            match &block.when {
                Some(when) => {
                    self.asked(when, &place);
                    self.on_one_side(when, true, |walk| walk.block(&block.content, &place));
                }
                None => self.block(&block.content, &place),
            }
        }
    }

    /// Walks over what shows when a condition holds, or over what shows when it does not.
    fn on_one_side(&mut self, condition: &Condition, holds: bool, walk: impl FnOnce(&mut Self)) {
        let is_known = matches!(condition, Condition::NotKnown(_)) != holds;
        let known = self.known.len();
        if is_known {
            self.known.push(condition.field().clone());
        }
        self.unread += usize::from(!is_known);
        walk(self);
        self.unread -= usize::from(!is_known);
        self.known.truncate(known);
    }

    fn block(&mut self, content: &Content, place: &str) {
        match content {
            Content::Heading { line, .. } | Content::Text { line } | Content::Quote { line } => {
                self.keep(line, place);
            }
            Content::Personal(personal) => {
                self.keep(&personal.otherwise, place);
            }
            Content::List { items, .. } => {
                for item in items {
                    self.keep(item, place);
                }
            }
            Content::Button { line, to } => {
                let label = self.keep(line, place);
                self.note_values(to, place);
                let to = to.clone();
                self.note(place, Part::Button { label, to });
            }
            Content::Picture { words, to, .. } => {
                self.note(place, Part::Picture(words.clone()));
                if let Some(to) = to {
                    self.link(words, to, place);
                }
            }
            Content::Columns { columns } => {
                for (index, column) in columns.iter().enumerate() {
                    self.blocks(column, &format!("{place}.columns.{}", index + 1));
                }
            }
            Content::Line | Content::Space { .. } => {}
        }
    }

    /// Keeps a line of the text and answers what somebody reads there.
    fn keep(&mut self, line: &Line, place: &str) -> String {
        let said = self.line(line, place);
        let read = said.read.trim().to_owned();
        self.lines.push(said);
        read
    }

    fn line(&mut self, line: &Line, place: &str) -> Said {
        let mut said = Said {
            place: place.to_owned(),
            ..Said::default()
        };
        self.pieces(line, &mut said);
        said
    }

    fn pieces(&mut self, line: &Line, said: &mut Said) {
        for piece in line {
            match piece {
                Piece::Words(words) => {
                    said.typed.push_str(&words.text);
                    self.read(&words.text, &words.style, said);
                }
                Piece::Break => {
                    said.typed.push('\n');
                    self.read("\n", &Style::default(), said);
                }
                Piece::Field(field) => {
                    let name = field.field.clone();
                    let is_safe = field.when_empty.is_some() || self.known.contains(&name);
                    self.note(&said.place, Part::Field { name, is_safe });
                    said.typed.push(VALUE);
                    if let Some(WhenEmpty::Say(words)) = &field.when_empty {
                        said.typed.push_str(words);
                        said.typed.push(VALUE);
                    }
                    self.read(example(field.field.as_str()), &field.style, said);
                }
                Piece::When {
                    condition,
                    then,
                    otherwise,
                } => {
                    self.asked(condition, &said.place);
                    self.on_one_side(condition, true, |walk| walk.pieces(then, said));
                    said.typed.push(VALUE);
                    self.on_one_side(condition, false, |walk| walk.pieces(otherwise, said));
                    said.typed.push(VALUE);
                }
            }
        }
    }

    fn read(&mut self, text: &str, style: &Style, said: &mut Said) {
        if self.unread == 0 {
            said.read.push_str(text);
        }
        if let Some(to) = &style.link {
            self.link(text, to, &said.place);
        }
    }

    /// Notes a link. Pieces beside each other that lead to the same page are one link.
    fn link(&mut self, text: &str, to: &LinkTo, place: &str) {
        let mut before = self.parts.iter_mut().rev();
        let before = before.find(|(_, part)| !matches!(part, Part::Field { .. } | Part::Asked(_)));
        if let Some((at, Part::Link { label, to: same })) = before
            && at == place
            && same == to
        {
            label.push_str(text);
            return;
        }
        self.note_values(to, place);
        let label = text.to_owned();
        let to = to.clone();
        self.note(place, Part::Link { label, to });
    }

    /// Notes the fields in the address of a link.
    fn note_values(&mut self, to: &LinkTo, place: &str) {
        match to {
            LinkTo::Address { values, .. } => {
                for value in values {
                    self.note(place, Part::Asked(value.field.clone()));
                }
            }
            // Every sender knows the way out.
            LinkTo::Given(field) if field.as_str() == WAY_OUT => {}
            LinkTo::Given(field) => self.note(place, Part::Asked(field.clone())),
        }
    }

    fn asked(&mut self, condition: &Condition, place: &str) {
        self.note(place, Part::Asked(condition.field().clone()));
    }

    fn note(&mut self, place: &str, part: Part) {
        self.parts.push((place.to_owned(), part));
    }
}
