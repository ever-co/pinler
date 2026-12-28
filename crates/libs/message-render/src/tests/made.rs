// SPDX-License-Identifier: Apache-2.0
//! Makes texts nobody would write, the same ones in every run: signs of Markdown in every place, styles that touch each
//! other, conditions inside conditions.

use ever_pinler_templates_api::{
    Block, Blocks, Condition, Content, Field, FieldName, HeadingSize, Line, LinkTo, PersonalPlace,
    PictureId, Piece, QueryValue, Style, TemplateText, WhenEmpty, Words,
};
use uuid::Uuid;

/// Words and signs. Most of them mean something to Markdown or to the places for values.
const PIECES: [&str; 68] = [
    "Hello",
    "a",
    "boats",
    "Über",
    "日本",
    "🚤",
    "3",
    " ",
    "  ",
    "\u{a0}",
    "*",
    "**",
    "***",
    "_",
    "__",
    "`",
    "```",
    "~~~",
    "~",
    "#",
    "##",
    "# ",
    "- ",
    "-",
    "---",
    "--- ",
    "+ ",
    "1. ",
    "1) ",
    "12.",
    "> ",
    ">",
    "[",
    "]",
    "](",
    "(",
    ")",
    "![",
    "!",
    "[^a]",
    "[a]: https://example.com",
    "<",
    "<b>",
    "</b>",
    "<!-- a -->",
    "<https://example.com>",
    "https://example.com",
    "&",
    "&amp;",
    "&#35;",
    "\\",
    "\\\\",
    "\\n",
    "\"",
    "'",
    "{",
    "}",
    "{{",
    "}}",
    "{%",
    "%}",
    "{#",
    "{{ contact.first_name }}",
    "|",
    "| a | b |",
    ":::",
    "::: end",
    ".",
];

const FIELDS: [&str; 5] = [
    "contact.first_name",
    "contact.company",
    "membership.source_site",
    "membership.from_app",
    "audience.name",
];

const ADDRESSES: [&str; 9] = [
    "https://example.com",
    "https://example.com/a_b_c?colour=blue&size=2#top",
    "https://example.com/(a)",
    "https://example.com/a(b",
    "https://example.com/?a=&amp;b=1",
    "https://example.com/a|b",
    "https://example.com/{{a}}*b*",
    "https://example.com/?#what?",
    "mailto:help@example.com?subject=Hello",
];

/// Makes the next number of a row that is always the same.
pub(crate) struct Maker(u64);

impl Maker {
    pub(crate) const fn new(start: u64) -> Self {
        Self(start)
    }

    /// A number below this one.
    fn below(&mut self, end: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^= mixed >> 31;
        usize::try_from(mixed % u64::try_from(end).expect("a number")).expect("a number")
    }

    fn one_in(&mut self, end: usize) -> bool {
        self.below(end) == 0
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }

    fn many<T>(
        &mut self,
        least: usize,
        most: usize,
        mut make: impl FnMut(&mut Self) -> T,
    ) -> Vec<T> {
        let count = least + self.below(most - least + 1);
        (0..count).map(|_| make(self)).collect()
    }

    fn words(&mut self, most: usize) -> String {
        self.many(1, most, |maker| maker.pick(&PIECES)).concat()
    }

    fn field(&mut self) -> FieldName {
        FieldName::parse(self.pick(&FIELDS)).expect("a field")
    }

    fn link(&mut self) -> LinkTo {
        if self.one_in(4) {
            return LinkTo::Given(FieldName::parse("links.confirm").expect("a link"));
        }
        let address = self.pick(&ADDRESSES).to_owned();
        let most = if address.starts_with("mailto:") { 0 } else { 2 };
        let values = self.many(0, most, |maker| QueryValue {
            name: maker.pick(&["name", "a_b", "x.y-z"]).to_owned(),
            field: maker.field(),
        });
        LinkTo::Address { address, values }
    }

    fn style(&mut self, has_links: bool) -> Style {
        Style {
            bold: self.one_in(3),
            italic: self.one_in(3),
            link: (has_links && self.one_in(4)).then(|| self.link()),
        }
    }

    fn condition(&mut self) -> Condition {
        let field = self.field();
        match self.below(3) {
            0 => Condition::Known(field),
            1 => Condition::NotKnown(field),
            _ => Condition::IsYes(field),
        }
    }

    fn when_empty(&mut self) -> Option<WhenEmpty> {
        match self.below(3) {
            0 => None,
            1 => Some(WhenEmpty::LeaveOut),
            _ => Some(WhenEmpty::Say(self.words(3))),
        }
    }

    /// The pieces of a line. `is_plain` leaves out what a subject may not have.
    fn pieces(&mut self, least: usize, depth: usize, is_plain: bool, has_links: bool) -> Line {
        self.many(least, 5, |maker| {
            let style = if is_plain {
                Style::default()
            } else {
                maker.style(has_links)
            };
            match maker.below(10) {
                0 | 1 => Piece::Field(Field {
                    field: maker.field(),
                    when_empty: maker.when_empty(),
                    style,
                }),
                2 if !is_plain => Piece::Break,
                3 if depth < 3 => Piece::When {
                    condition: maker.condition(),
                    then: maker.pieces(0, depth + 1, is_plain, has_links),
                    otherwise: maker.pieces(0, depth + 1, is_plain, has_links),
                },
                _ => Piece::Words(Words {
                    text: maker.words(4),
                    style,
                }),
            }
        })
    }

    /// A line that says something.
    fn line(&mut self, is_plain: bool, has_links: bool) -> Line {
        let mut line = self.pieces(0, 0, is_plain, has_links);
        let place = self.below(line.len() + 1);
        let piece = Piece::Words(Words {
            text: format!("{}x{}", self.words(1), self.words(1)),
            style: Style::default(),
        });
        line.insert(place, piece);
        line
    }

    fn content(&mut self, number: usize, in_column: bool) -> Content {
        match self.below(if in_column { 9 } else { 11 }) {
            0 | 1 => Content::Text {
                line: self.line(false, true),
            },
            2 => Content::Heading {
                size: self.pick(&[HeadingSize::Large, HeadingSize::Small]),
                line: self.line(false, true),
            },
            3 | 4 => Content::List {
                numbered: self.one_in(2),
                items: self.many(1, 4, |maker| maker.line(false, true)),
            },
            5 => Content::Quote {
                line: self.line(false, true),
            },
            6 => Content::Button {
                line: self.line(false, false),
                to: self.link(),
            },
            7 => Content::Picture {
                picture: PictureId(Uuid::from_u128(number as u128)),
                words: if self.one_in(3) {
                    String::new()
                } else {
                    self.words(4)
                },
                to: self.one_in(2).then(|| self.link()),
            },
            8 => match self.below(2) {
                0 => Content::Line,
                _ => Content::Space { height: 24 },
            },
            9 => Content::Columns {
                columns: self.many(2, 3, |maker| {
                    maker.many(1, 3, |maker| maker.block(number, true))
                }),
            },
            _ => Content::Text {
                line: vec![Piece::Words(Words {
                    text: self.words(3) + "x",
                    style: Style {
                        link: Some(self.link()),
                        ..Style::default()
                    },
                })],
            },
        }
    }

    fn block(&mut self, number: usize, in_column: bool) -> Block {
        Block {
            when: self.one_in(3).then(|| self.condition()),
            content: self.content(number, in_column),
        }
    }

    /// A text that can be saved.
    pub(crate) fn text(&mut self) -> TemplateText {
        let mut blocks = Vec::new();
        for number in 0..=self.below(8) {
            blocks.push(self.block(number, false));
        }
        for number in 0..self.below(3) {
            let place = Content::Personal(PersonalPlace {
                place: format!("place-{number}"),
                about: self.words(4) + "x",
                sentences: 2,
                otherwise: self.line(false, true),
            });
            let at = self.below(blocks.len() + 1);
            blocks.insert(at, place.into());
        }
        let mut text = TemplateText {
            subject: self.line(true, false),
            preview: self.pieces(0, 0, true, false),
            body: Blocks::new(blocks),
        };
        // Both have a length, and what they hold is made by chance.
        while text
            .check()
            .is_err_and(|wrong| !wrong.errors[0].path.starts_with("blocks"))
        {
            text.subject = self.line(true, false);
            text.preview = self.pieces(0, 0, true, false);
        }
        text
    }
}
