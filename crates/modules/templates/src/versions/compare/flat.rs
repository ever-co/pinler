// SPDX-License-Identifier: Apache-2.0
//! The blocks of a text one below the other, those in columns too, each with the words a person reads.

use ever_pinler_templates_api::{
    Block, Condition, Content, HeadingSize, Line, LinkTo, PersonalPlace, PictureId, Piece, Style,
    WhenEmpty,
};

use super::words::{Budget, Token, Told, count, cut, stayed, whole};
use super::{BlockChange, What};

/// What a block is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BlockKind {
    Heading,
    Text,
    List,
    Quote,
    Button,
    Picture,
    Line,
    Space,
    Columns,
    Personal,
}

/// What can be different about a block beside its words and its links.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Other {
    /// When it shows.
    Condition,
    /// Bold, italic, size, height, numbers, how many columns, or which words a link stands on.
    Look,
    /// It is another picture.
    Picture,
    /// What a sentence written for one person should be about, or how many there are.
    Instruction,
}

/// An address a link of a block has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkChange {
    pub(crate) told: Told,
    pub(crate) address: String,
}

/// A block, with what a person reads in it.
pub(super) struct Flat<'a> {
    block: &'a Block,
    pub(super) place: String,
    /// The number of its column, and 0 outside of columns.
    pub(super) column: usize,
    pub(super) kind: BlockKind,
    pub(super) tokens: Vec<Token>,
    /// How many words it has.
    pub(super) words: usize,
    links: Vec<String>,
    parts: Parts<'a>,
}

/// What a block has beside words and links.
#[derive(PartialEq, Eq, Default)]
struct Parts<'a> {
    size: Option<HeadingSize>,
    numbered: bool,
    height: u8,
    columns: usize,
    picture: Option<PictureId>,
    personal: Option<(&'a str, &'a str, u8)>,
}

pub(super) fn flat(blocks: &[Block]) -> Vec<Flat<'_>> {
    let mut all = Vec::new();
    add(blocks, "blocks", 0, &mut all);
    all
}

fn add<'a>(blocks: &'a [Block], path: &str, column: usize, all: &mut Vec<Flat<'a>>) {
    for (index, block) in blocks.iter().enumerate() {
        let place = format!("{path}.{}", index + 1);
        all.push(Flat::of(block, place.clone(), column));
        if let Content::Columns { columns } = &block.content {
            for (index, blocks) in columns.iter().enumerate() {
                let path = format!("{place}.columns.{}", index + 1);
                add(blocks, &path, index + 1, all);
            }
        }
    }
}

impl<'a> Flat<'a> {
    fn of(block: &'a Block, place: String, column: usize) -> Self {
        let mut read = Reader::default();
        let mut parts = Parts::default();
        let kind = match &block.content {
            Content::Heading { size, line } => {
                parts.size = Some(*size);
                read.line(line);
                BlockKind::Heading
            }
            Content::Text { line } => {
                read.line(line);
                BlockKind::Text
            }
            Content::List { numbered, items } => {
                parts.numbered = *numbered;
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        read.sign("\n", &Style::default());
                    }
                    read.line(item);
                }
                BlockKind::List
            }
            Content::Quote { line } => {
                read.line(line);
                BlockKind::Quote
            }
            Content::Button { line, to } => {
                read.line(line);
                read.link(to);
                BlockKind::Button
            }
            Content::Picture { picture, words, to } => {
                parts.picture = Some(*picture);
                read.words(words, &Style::default());
                if let Some(to) = to {
                    read.link(to);
                }
                BlockKind::Picture
            }
            Content::Line => BlockKind::Line,
            Content::Space { height } => {
                parts.height = *height;
                BlockKind::Space
            }
            Content::Columns { columns } => {
                parts.columns = columns.len();
                BlockKind::Columns
            }
            Content::Personal(PersonalPlace {
                place,
                about,
                sentences,
                otherwise,
            }) => {
                parts.personal = Some((place, about, *sentences));
                read.line(otherwise);
                BlockKind::Personal
            }
        };
        Self {
            block,
            place,
            column,
            kind,
            words: count(&read.tokens),
            tokens: read.tokens,
            links: read.links,
            parts,
        }
    }

    /// Whether it is the same block at the same place among the columns. What stands in columns is compared by itself.
    pub(super) fn is_same(&self, other: &Self) -> bool {
        let is_equal = match (&self.block.content, &other.block.content) {
            (Content::Columns { .. }, Content::Columns { .. }) => {
                self.parts == other.parts && self.block.when == other.block.when
            }
            _ => self.block == other.block,
        };
        is_equal && self.column == other.column
    }

    /// It as something that went, came or stayed as a whole.
    pub(super) fn alone(&self, what: What, told: Told) -> BlockChange {
        let links = self.links.iter().map(|address| LinkChange {
            told,
            address: address.clone(),
        });
        BlockChange {
            what,
            place: self.place.clone(),
            kind: self.kind,
            words: whole(&self.tokens, told),
            links: links.collect(),
            others: Vec::new(),
        }
    }

    /// The addresses of the links of both states, in the order they are read.
    pub(super) fn links(&self, after: &Self, budget: &mut Budget) -> Vec<LinkChange> {
        let mut told = Vec::new();
        let mut add = |fate, links: &[String]| {
            told.extend(links.iter().map(|address| LinkChange {
                told: fate,
                address: address.clone(),
            }));
        };
        let (mut from, mut to) = (0, 0);
        let stayed = stayed(&self.links, &after.links, budget, |one, other| one == other);
        let end = (self.links.len(), after.links.len());
        for (next_old, next_new) in stayed.into_iter().chain([end]) {
            add(Told::Removed, &self.links[from..next_old]);
            add(Told::Added, &after.links[to..next_new]);
            add(
                Told::Same,
                after.links.get(next_new..=next_new).unwrap_or_default(),
            );
            (from, to) = (next_old + 1, next_new + 1);
        }
        told
    }

    /// What is different beside words and links.
    pub(super) fn others(&self, after: &Self) -> Vec<Other> {
        let (old, new) = (&self.parts, &after.parts);
        let look = |parts: &Parts<'_>| (parts.size, parts.numbered, parts.height, parts.columns);
        let is_other = [
            (self.block.when != after.block.when, Other::Condition),
            (look(old) != look(new), Other::Look),
            (old.picture != new.picture, Other::Picture),
            (old.personal != new.personal, Other::Instruction),
        ];
        let others = is_other.into_iter().filter(|(is_other, _)| *is_other);
        others.map(|(_, other)| other).collect()
    }
}

/// The words of a line without a block around it, such as the subject.
pub(super) fn line_of(line: &Line) -> Vec<Token> {
    let mut read = Reader::default();
    read.line(line);
    read.tokens
}

/// Reads lines. Fields and conditions are written as in a text in Markdown.
#[derive(Default)]
struct Reader {
    tokens: Vec<Token>,
    links: Vec<String>,
    /// The link of the piece before.
    open: Option<LinkTo>,
    /// Whether the piece before was written words, which this one may go on with in the middle of a word.
    after_words: bool,
}

impl Reader {
    fn line(&mut self, line: &Line) {
        for piece in line {
            match piece {
                Piece::Words(words) => self.words(&words.text, &words.style),
                Piece::Field(field) => {
                    let name = &field.field;
                    let text = match &field.when_empty {
                        None => format!("{{{{ {name} }}}}"),
                        Some(WhenEmpty::Say(words)) => {
                            format!("{{{{ {name} | default(\"{words}\") }}}}")
                        }
                        Some(WhenEmpty::LeaveOut) => format!("{{{{ {name} | leave_out }}}}"),
                    };
                    self.sign(&text, &field.style);
                }
                Piece::Break => self.sign("\n", &Style::default()),
                Piece::When {
                    condition,
                    then,
                    otherwise,
                } => {
                    let asks = match condition {
                        Condition::Known(field) => format!("{{% if {field} %}}"),
                        Condition::NotKnown(field) => format!("{{% if not {field} %}}"),
                        Condition::IsYes(field) => format!("{{% if {field} is yes %}}"),
                    };
                    self.sign(&asks, &Style::default());
                    self.line(then);
                    if !otherwise.is_empty() {
                        self.sign("{% else %}", &Style::default());
                        self.line(otherwise);
                    }
                    self.sign("{% endif %}", &Style::default());
                }
            }
        }
    }

    fn words(&mut self, text: &str, style: &Style) {
        self.follow(style);
        for part in cut(text) {
            let last = self.tokens.last_mut().filter(|_| self.after_words);
            if !last.is_some_and(|last| last.takes_in(part, style)) {
                self.tokens.push(Token::new(part, style));
            }
            self.after_words = true;
        }
    }

    fn sign(&mut self, text: &str, style: &Style) {
        self.follow(style);
        self.tokens.push(Token::new(text, style));
        self.after_words = false;
    }

    /// Notes the link of a piece, once for pieces beside each other.
    fn follow(&mut self, style: &Style) {
        if self.open != style.link {
            self.open.clone_from(&style.link);
            if let Some(link) = &style.link {
                self.link(link);
            }
        }
    }

    fn link(&mut self, to: &LinkTo) {
        self.links.push(match to {
            LinkTo::Address { address, values } => {
                let values = values
                    .iter()
                    .map(|value| format!(" + {}={{{{ {} }}}}", value.name, value.field));
                std::iter::once(address.clone()).chain(values).collect()
            }
            LinkTo::Given(field) => format!("{{{{ {field} }}}}"),
        });
    }
}
