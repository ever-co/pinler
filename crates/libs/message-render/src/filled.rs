// SPDX-License-Identifier: Apache-2.0
//! A text with the values of one person in it, before it becomes HTML and plain text.

use ever_pinler_templates_api::{FieldName, GoesTo, HeadingSize, PictureId};

/// What one person reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Filled {
    /// The subject, in one line.
    pub(crate) subject: String,
    /// What a mail program shows beside the subject, in one line.
    pub(crate) preview: String,
    /// The blocks that show for this person, each with something in it.
    pub(crate) blocks: Vec<FilledBlock>,
}

/// A line without conditions and without fields.
pub(crate) type FilledLine = Vec<FilledPiece>;

/// A piece of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FilledPiece {
    /// Words. A value is always inside them, and none of its characters is a sign.
    Words {
        /// The words.
        text: String,
        /// The field whose value they are.
        value: Option<FieldName>,
        /// Whether they are a value that runs against the text, see [`direction`](crate::direction).
        is_apart: bool,
        /// Bold.
        bold: bool,
        /// Italic.
        italic: bool,
        /// The page they open.
        link: Option<GoesTo>,
    },
    /// A new line in the same paragraph.
    Break,
}

/// A block that shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FilledBlock {
    /// A heading.
    Heading {
        /// How large.
        size: HeadingSize,
        /// What it says.
        line: FilledLine,
    },
    /// A paragraph.
    Text(FilledLine),
    /// A list.
    List {
        /// Whether it counts its items.
        numbered: bool,
        /// Its items.
        items: Vec<FilledLine>,
    },
    /// A quote.
    Quote(FilledLine),
    /// A button.
    Button {
        /// What stands on it.
        line: FilledLine,
        /// Where it leads.
        to: GoesTo,
    },
    /// A picture.
    Picture {
        /// Which one.
        picture: PictureId,
        /// What it shows, in words.
        words: String,
        /// The page it opens.
        to: Option<GoesTo>,
    },
    /// A line across.
    Line,
    /// Empty space, so many pixels high.
    Space(u8),
    /// Columns beside each other. One of them may be empty for this person.
    Columns(Vec<Vec<Self>>),
}
