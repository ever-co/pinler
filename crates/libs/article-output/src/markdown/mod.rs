// SPDX-License-Identifier: Apache-2.0
//! Markdown with the extensions of GitHub, written as HTML the way the product has always written it.
//!
//! The crate `markdown` reads the text into a tree. Sites store the HTML, so what is written for each part follows the
//! library the product used before, down to the line ends: they are taken over from the text where it has them, and
//! added where it has none. Its rules (micromark 4.0 and its GitHub extensions, MIT, see `CREDITS.md`) are written anew
//! here.

mod bars;
mod blocks;
mod code;
mod columns;
mod containers;
mod cost;
mod fences;
mod given;
mod heads;
mod inline;
mod marks;
mod mdx;
mod notes;
mod phrasing;
mod place;
mod prepare;
mod reading;
mod source;
mod stand_ins;
mod steps;
mod table;
mod tags;
mod writer;

use std::ops::Range;

pub(crate) use self::cost::{Cost, cost};
use self::given::GivenText;
pub(crate) use self::mdx::{MdxMarks, with_block_starts};
use self::reading::Reading;
pub(crate) use self::reading::{read, take_apart};
use crate::html::escape_html;
use crate::work::Work;

/// The HTML of a text, and the paragraphs that stand directly in it and not in a quote, a list or a note.
pub(crate) struct Rendered {
    pub(crate) html: String,
    pub(crate) paragraphs: Vec<Paragraph>,
    text: GivenText,
}

impl Rendered {
    /// Where one of the paragraphs ends in the Markdown, in bytes.
    pub(crate) fn end_in(&self, markdown: &str, paragraph: &Paragraph) -> usize {
        self.text.original_place(markdown, paragraph.end)
    }
}

/// One such paragraph.
pub(crate) struct Paragraph {
    /// Where it stands in the HTML.
    pub(crate) html: Range<usize>,
    /// Where it ends in the text the crate got.
    end: usize,
}

/// Writes the HTML of a text. HTML inside it is escaped.
pub(crate) fn render(markdown: &str, work: &Work) -> Rendered {
    let Some(reading) = Reading::new(markdown, work) else {
        return Rendered {
            html: escape_html(markdown),
            paragraphs: Vec::new(),
            text: GivenText::default(),
        };
    };
    let (html, paragraphs) = blocks::render(&reading.text.text, &reading.root);
    let text = reading.into_text();
    Rendered {
        html,
        paragraphs,
        text,
    }
}
