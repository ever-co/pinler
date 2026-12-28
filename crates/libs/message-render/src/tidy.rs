// SPDX-License-Identifier: Apache-2.0
//! One way to keep a text. An editor may hand over the same words in one piece or in five, and a reader sees no
//! difference, so neither a draft nor the mark of a version may see one.

use ever_pinler_templates_api::{Block, Content, Line, Piece, TemplateText};

/// The text with pieces of one look joined, and without pieces that hold nothing. A list nobody wrote in yet has one empty
/// item.
#[must_use]
pub fn tidy(mut text: TemplateText) -> TemplateText {
    line(&mut text.subject);
    line(&mut text.preview);
    blocks(&mut text.body.blocks);
    text
}

fn blocks(blocks: &mut [Block]) {
    for block in blocks {
        match &mut block.content {
            Content::Heading { line: words, .. }
            | Content::Text { line: words }
            | Content::Quote { line: words }
            | Content::Button { line: words, .. } => line(words),
            Content::List { items, .. } => {
                items.iter_mut().for_each(line);
                if items.is_empty() {
                    items.push(Line::new());
                }
            }
            Content::Columns { columns } => {
                for column in columns {
                    self::blocks(column);
                }
            }
            Content::Personal(personal) => line(&mut personal.otherwise),
            Content::Picture { .. } | Content::Line | Content::Space { .. } => {}
        }
    }
}

pub(crate) fn line(words: &mut Line) {
    let mut tidy = Line::with_capacity(words.len());
    for mut piece in std::mem::take(words) {
        if let Piece::When {
            then, otherwise, ..
        } = &mut piece
        {
            line(then);
            line(otherwise);
        }
        match (tidy.last_mut(), piece) {
            (_, Piece::Words(next)) if next.text.is_empty() => {}
            (Some(Piece::Words(last)), Piece::Words(next)) if last.style == next.style => {
                last.text.push_str(&next.text);
            }
            (_, piece) => tidy.push(piece),
        }
    }
    *words = tidy;
}
