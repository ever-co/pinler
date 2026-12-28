// SPDX-License-Identifier: Apache-2.0
//! The blocks a text is made of.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::check::Wrong;
use crate::field::FieldName;
use crate::line::{
    Allows, Condition, Line, LinkTo, check_line, fields_of, says_something, written,
};
use crate::text::BLOCK_LENGTH;

/// How many blocks a text has at most, those in columns too.
pub const MAX_BLOCKS: usize = 200;

/// How many places for a personal text a text has at most.
pub const MAX_PERSONAL: usize = 3;

const PLACE_LENGTH: usize = 40;
const ABOUT_LENGTH: usize = 500;
const HEIGHTS: std::ops::RangeInclusive<u8> = 4..=96;

ever_pinler_core::id_type!(
    /// A picture that was sent up and is kept. An address on another server is none, because what is behind it could change
    /// after the yes.
    PictureId
);

/// The form the blocks are written in. A later form still reads this one, and a saved version is never written again.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum BlocksForm {
    /// The first form.
    #[default]
    #[serde(rename = "1")]
    First,
}

/// The text of a message, from top to bottom.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Blocks {
    /// The form they are written in.
    pub v: BlocksForm,
    /// The blocks: 1 to [`MAX_BLOCKS`].
    pub blocks: Vec<Block>,
}

impl Blocks {
    /// These blocks in the form of today.
    #[must_use]
    pub const fn new(blocks: Vec<Block>) -> Self {
        Self {
            v: BlocksForm::First,
            blocks,
        }
    }
}

/// One block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Block {
    /// When it shows. Left out: always.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<Condition>,
    /// What it is.
    pub content: Content,
}

impl From<Content> for Block {
    fn from(content: Content) -> Self {
        Self {
            when: None,
            content,
        }
    }
}

/// What a block is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Content {
    /// A heading.
    Heading {
        /// How large.
        size: HeadingSize,
        /// What it says.
        line: Line,
    },
    /// A paragraph.
    Text {
        /// What it says.
        line: Line,
    },
    /// A list.
    List {
        /// Whether it counts its items.
        numbered: bool,
        /// Its items.
        items: Vec<Line>,
    },
    /// A quote.
    Quote {
        /// What it says.
        line: Line,
    },
    /// A button.
    Button {
        /// What stands on it. No link of its own.
        line: Line,
        /// Where it leads.
        to: LinkTo,
    },
    /// A picture.
    Picture {
        /// Which one.
        picture: PictureId,
        /// What it shows, in words, for whoever does not see it. Empty when it only decorates.
        words: String,
        /// The page it opens.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<LinkTo>,
    },
    /// A line across.
    Line,
    /// Empty space.
    Space {
        /// How high, in pixels: 4 to 96.
        height: u8,
    },
    /// Two or three columns beside each other. No columns stand inside a column.
    Columns {
        /// The blocks of each column.
        columns: Vec<Vec<Block>>,
    },
    /// A place for sentences written for one person.
    Personal(PersonalPlace),
}

/// How large a heading is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum HeadingSize {
    /// The title of the text.
    Large,
    /// The title of a part.
    Small,
}

/// A place for sentences written for one person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PersonalPlace {
    /// Its name in this text, such as `opening`.
    pub place: String,
    /// What the sentences should be about.
    pub about: String,
    /// How many sentences at most: 1 to 3.
    pub sentences: u8,
    /// What stands here for people nothing is known about.
    pub otherwise: Line,
}

/// Walks over the blocks and notes what is wrong. A place is named as `blocks.3.columns.1.2`, counted from 1.
#[derive(Default)]
struct Walk {
    blocks: usize,
    places: Vec<String>,
}

impl Blocks {
    pub(crate) fn check(&self, wrong: &mut Wrong) {
        let mut walk = Walk::default();
        walk.blocks(&self.blocks, "blocks", false, wrong);
        if self.blocks.is_empty() {
            wrong.missing("blocks", "must have at least one block");
        }
        if walk.blocks > MAX_BLOCKS {
            wrong.add("blocks", format!("must be at most {MAX_BLOCKS} blocks"));
        }
        if walk.places.len() > MAX_PERSONAL {
            let sentence = format!("must have at most {MAX_PERSONAL} places for a personal text");
            wrong.add("blocks", sentence);
        }
    }

    pub(crate) fn fields(&self, found: &mut BTreeSet<FieldName>) {
        fields_of_blocks(&self.blocks, found);
    }
}

fn fields_of_blocks(blocks: &[Block], found: &mut BTreeSet<FieldName>) {
    for block in blocks {
        if let Some(when) = &block.when {
            found.insert(when.field().clone());
        }
        match &block.content {
            Content::Heading { line, .. } | Content::Text { line } | Content::Quote { line } => {
                fields_of(line, found);
            }
            Content::List { items, .. } => items.iter().for_each(|item| fields_of(item, found)),
            Content::Button { line, to } => {
                fields_of(line, found);
                to.fields(found);
            }
            Content::Picture { to, .. } => {
                if let Some(to) = to {
                    to.fields(found);
                }
            }
            Content::Line | Content::Space { .. } => {}
            Content::Columns { columns } => {
                for column in columns {
                    fields_of_blocks(column, found);
                }
            }
            Content::Personal(personal) => fields_of(&personal.otherwise, found),
        }
    }
}

impl Walk {
    fn blocks(&mut self, blocks: &[Block], path: &str, in_column: bool, wrong: &mut Wrong) {
        self.blocks += blocks.len();
        for (index, block) in blocks.iter().enumerate() {
            let path = format!("{path}.{}", index + 1);
            self.content(&block.content, &path, in_column, wrong);
        }
    }

    fn content(&mut self, content: &Content, path: &str, in_column: bool, wrong: &mut Wrong) {
        match content {
            Content::Heading { line, .. } | Content::Text { line } | Content::Quote { line } => {
                full_line(line, Allows::Everything, path, wrong);
            }
            Content::List { items, .. } => check_items(items, path, wrong),
            Content::Button { line, to } => {
                full_line(line, Allows::NoLink, path, wrong);
                to.check(path, wrong);
            }
            Content::Picture { words, to, .. } => {
                wrong.length(path, words, ABOUT_LENGTH);
                wrong.one_line(path, words);
                if let Some(to) = to {
                    to.check(path, wrong);
                }
            }
            Content::Line => {}
            Content::Space { height } => {
                if !HEIGHTS.contains(height) {
                    wrong.add(path, "must be 4 to 96 pixels high");
                }
            }
            Content::Columns { columns } => self.columns(columns, path, in_column, wrong),
            Content::Personal(personal) => self.personal(personal, path, wrong),
        }
    }

    fn columns(&mut self, columns: &[Vec<Block>], path: &str, in_column: bool, wrong: &mut Wrong) {
        if in_column {
            wrong.add(path, "must have no columns inside a column");
            return;
        }
        let rule = "must be two or three columns with something in each";
        if !matches!(columns.len(), 2 | 3) {
            wrong.add(path, rule);
        } else if columns.iter().any(Vec::is_empty) {
            wrong.missing(path, rule);
        }
        for (index, column) in columns.iter().enumerate() {
            let path = format!("{path}.columns.{}", index + 1);
            self.blocks(column, &path, true, wrong);
        }
    }

    fn personal(&mut self, personal: &PersonalPlace, path: &str, wrong: &mut Wrong) {
        let name = &personal.place;
        let is_letter =
            |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
        let is_name = (1..=PLACE_LENGTH).contains(&name.len()) && name.bytes().all(is_letter);
        if !is_name || self.places.contains(name) {
            wrong.add(path, "must have a name of its own, such as opening");
        }
        self.places.push(name.clone());
        if personal.about.trim().is_empty() {
            wrong.missing(path, "must say what the sentences are about");
        }
        wrong.length(path, &personal.about, ABOUT_LENGTH);
        wrong.one_line(path, &personal.about);
        if !(1..=3).contains(&personal.sentences) {
            wrong.add(path, "must be one to three sentences");
        }
        if !says_something(&personal.otherwise) {
            wrong.missing(
                path,
                "Say what stands here for people we know nothing about.",
            );
        }
        wrong.count(path, written(&personal.otherwise), BLOCK_LENGTH);
        check_line(&personal.otherwise, Allows::Everything, path, wrong);
    }
}

/// A line that has to say something and is not too long.
fn full_line(line: &Line, allows: Allows, path: &str, wrong: &mut Wrong) {
    if !says_something(line) {
        wrong.missing(path, "must not be empty");
    }
    wrong.count(path, written(line), BLOCK_LENGTH);
    check_line(line, allows, path, wrong);
}

fn check_items(items: &[Line], path: &str, wrong: &mut Wrong) {
    if items.is_empty() || !items.iter().all(|item| says_something(item)) {
        wrong.missing(path, "must have items that say something");
    }
    let length = items.iter().map(|item| written(item)).sum();
    wrong.count(path, length, BLOCK_LENGTH);
    for item in items {
        check_line(item, Allows::Everything, path, wrong);
    }
}
