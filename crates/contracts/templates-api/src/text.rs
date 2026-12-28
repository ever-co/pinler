// SPDX-License-Identifier: Apache-2.0
//! A text, and the two ways to write it.

use std::collections::BTreeSet;

use ever_pinler_core::problem::Problem;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::block::Blocks;
use crate::check::Wrong;
use crate::field::FieldName;
use crate::line::{Allows, Line, check_line, fields_of, says_something, written};

/// The longest subject, in characters.
pub const SUBJECT_LENGTH: usize = 200;

/// The longest preview, in characters.
pub const PREVIEW_LENGTH: usize = 200;

/// The longest block, in characters.
pub const BLOCK_LENGTH: usize = 20_000;

/// The longest text in Markdown, in characters.
pub const MARKDOWN_LENGTH: usize = 200_000;

/// The longest subject or preview as it is written, with its fields and conditions, in characters.
pub const MARKDOWN_LINE_LENGTH: usize = 2_000;

/// The words of a template, as every module reads them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TemplateText {
    /// The subject: words, fields and conditions.
    pub subject: Line,
    /// What a mail program shows beside the subject. It may be empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preview: Line,
    /// The text.
    pub body: Blocks,
}

impl TemplateText {
    /// Whether it can be saved, or the refusal with each wrong place. Whether its fields exist is asked where they are
    /// known.
    pub fn check(&self) -> Result<(), Problem> {
        let mut wrong = Wrong::default();
        self.note(&mut wrong);
        wrong.finish()
    }

    /// Whether it can be kept while somebody writes it. What is missing is not wrong yet: an empty subject, a button
    /// that leads nowhere. What a text may never hold is, and so is what is too long.
    pub fn check_draft(&self) -> Result<(), Problem> {
        let mut wrong = Wrong::in_a_draft();
        self.note(&mut wrong);
        wrong.finish()
    }

    pub(crate) fn note(&self, wrong: &mut Wrong) {
        if !says_something(&self.subject) {
            wrong.missing("subject", "must not be empty");
        }
        wrong.count("subject", written(&self.subject), SUBJECT_LENGTH);
        check_line(&self.subject, Allows::PlainWords, "subject", wrong);
        wrong.count("preview", written(&self.preview), PREVIEW_LENGTH);
        check_line(&self.preview, Allows::PlainWords, "preview", wrong);
        self.body.check(wrong);
    }

    /// Every field it names, in the order of their names: those it shows, those that decide what shows, and those in the
    /// query of a link. The links that come with a filling are not among them.
    #[must_use]
    pub fn fields(&self) -> Vec<FieldName> {
        let mut found = BTreeSet::new();
        fields_of(&self.subject, &mut found);
        fields_of(&self.preview, &mut found);
        self.body.fields(&mut found);
        found.into_iter().collect()
    }
}

/// A text as somebody wrote it. Both ways become the same blocks, and only the blocks are kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Written {
    /// In blocks.
    Blocks(TemplateText),
    /// In Markdown with `{{ field }}`, `{% if %}` and `{% include %}`.
    Markdown {
        /// The subject. It may hold fields and conditions.
        subject: String,
        /// The preview, in the same way.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        preview: String,
        /// The text.
        body: String,
    },
}

impl Written {
    /// Notes what is wrong with it. Markdown is only measured here. The library that reads it finds the rest, each with
    /// its line.
    pub(crate) fn note(&self, wrong: &mut Wrong) {
        match self {
            Self::Blocks(text) => text.note(wrong),
            Self::Markdown {
                subject,
                preview,
                body,
            } => {
                if subject.trim().is_empty() {
                    wrong.add("subject", "must not be empty");
                }
                if body.trim().is_empty() {
                    wrong.add("body", "must not be empty");
                }
                wrong.length("subject", subject, MARKDOWN_LINE_LENGTH);
                wrong.length("preview", preview, MARKDOWN_LINE_LENGTH);
                wrong.length("body", body, MARKDOWN_LENGTH);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use uuid::Uuid;

    use super::*;
    use crate::block::{Block, Content, MAX_BLOCKS, PersonalPlace, PictureId};
    use crate::line::{
        Condition, Field, LinkTo, MAX_DEPTH, Piece, QueryValue, Style, WhenEmpty, Words,
    };

    fn field(name: &str) -> FieldName {
        FieldName::parse(name).expect("a field")
    }

    fn words(text: &str) -> Line {
        let text = text.to_owned();
        vec![Piece::Words(Words {
            text,
            style: Style::default(),
        })]
    }

    fn paragraph(text: &str) -> Block {
        Content::Text { line: words(text) }.into()
    }

    fn text_of(blocks: Vec<Block>) -> TemplateText {
        TemplateText {
            subject: words("Hello"),
            preview: Vec::new(),
            body: Blocks::new(blocks),
        }
    }

    /// The places that are refused, and the sentence of the first.
    fn wrong(text: &TemplateText) -> (Vec<String>, String) {
        let problem = text.check().expect_err("refused");
        assert_eq!(&*problem.message, "Check the template.");
        let first = problem.errors[0].message.clone();
        (
            problem.errors.into_iter().map(|one| one.path).collect(),
            first,
        )
    }

    fn wrong_block(content: Content) -> String {
        let (paths, sentence) = wrong(&text_of(vec![paragraph("Hi"), content.into()]));
        assert_eq!(paths, ["blocks.2"], "{sentence}");
        sentence
    }

    fn page() -> LinkTo {
        LinkTo::Address {
            address: "https://example.com/start".to_owned(),
            values: Vec::new(),
        }
    }

    #[test]
    fn each_length_is_allowed_at_its_edge_and_refused_after_it() {
        let mut text = text_of(vec![paragraph(&"a".repeat(BLOCK_LENGTH))]);
        text.subject = words(&"a".repeat(SUBJECT_LENGTH));
        text.preview = words(&"a".repeat(PREVIEW_LENGTH));
        assert_eq!(text.check(), Ok(()));
        text.subject = words(&"a".repeat(SUBJECT_LENGTH + 1));
        text.preview = words(&"a".repeat(PREVIEW_LENGTH + 1));
        text.body = Blocks::new(vec![paragraph(&"a".repeat(BLOCK_LENGTH + 1))]);
        let (paths, sentence) = wrong(&text);
        assert_eq!(paths, ["subject", "preview", "blocks.1"]);
        assert_eq!(sentence, "This text is too long: 201 of 200 characters.");
        let two_units = text_of(vec![paragraph(&"𝄞".repeat(BLOCK_LENGTH / 2 + 1))]);
        assert_eq!(
            wrong(&two_units).0,
            ["blocks.1"],
            "counted as a browser does"
        );
    }

    #[test]
    fn a_text_has_1_to_200_blocks_those_in_columns_too() {
        assert_eq!(text_of(vec![paragraph("a"); MAX_BLOCKS]).check(), Ok(()));
        assert_eq!(wrong(&text_of(Vec::new())).0, ["blocks"]);
        assert_eq!(
            wrong(&text_of(vec![paragraph("a"); MAX_BLOCKS + 1])).0,
            ["blocks"]
        );
        let columns = Content::Columns {
            columns: vec![vec![paragraph("a"); 99], vec![paragraph("a"); 100]],
        };
        assert_eq!(text_of(vec![columns.clone().into()]).check(), Ok(()));
        assert_eq!(
            wrong(&text_of(vec![columns.into(), paragraph("a")])).0,
            ["blocks"]
        );
    }

    #[test]
    fn a_subject_is_plain_words_in_one_line() {
        let mut text = text_of(vec![paragraph("Hi")]);
        text.subject.push(Piece::Field(Field {
            field: field("audience.name"),
            when_empty: Some(WhenEmpty::LeaveOut),
            style: Style::default(),
        }));
        assert_eq!(text.check(), Ok(()));
        text.subject.push(Piece::Break);
        assert_eq!(wrong(&text).1, "must be one line");
        text.subject.pop();
        text.subject.push(Piece::Words(Words {
            text: "now".to_owned(),
            style: Style {
                bold: true,
                ..Style::default()
            },
        }));
        assert_eq!(wrong(&text).1, "must be plain words");
        text.subject = words("Hello\r\nBcc: tom.berg@example.com");
        assert_eq!(wrong(&text).0, ["subject"]);
        text.subject = words("  ");
        assert_eq!(wrong(&text).1, "must not be empty");
    }

    #[test]
    fn every_block_says_what_is_wrong_with_it() {
        let empty = wrong_block(Content::Quote { line: words(" ") });
        assert_eq!(empty, "must not be empty");
        let no_items = Content::List {
            numbered: false,
            items: Vec::new(),
        };
        assert_eq!(wrong_block(no_items), "must have items that say something");
        let nowhere = Content::Button {
            line: words("Start"),
            to: LinkTo::Address {
                address: "http://example.com".to_owned(),
                values: Vec::new(),
            },
        };
        let sentence = wrong_block(nowhere);
        assert_eq!(
            sentence,
            "must be a link that starts with https:// or mailto:"
        );
        let mut two_links = words("Start");
        if let Some(Piece::Words(start)) = two_links.first_mut() {
            start.style.link = Some(page());
        }
        let two_links = Content::Button {
            line: two_links,
            to: page(),
        };
        assert_eq!(wrong_block(two_links), "must have no link inside another");
        for height in [3, 97] {
            let sentence = wrong_block(Content::Space { height });
            assert_eq!(sentence, "must be 4 to 96 pixels high");
        }
        let one = Content::Columns {
            columns: vec![vec![paragraph("a")]],
        };
        assert_eq!(
            wrong_block(one),
            "must be two or three columns with something in each"
        );
        let picture = Content::Picture {
            picture: PictureId(Uuid::nil()),
            words: "a".repeat(501),
            to: None,
        };
        assert_eq!(
            wrong_block(picture),
            "This text is too long: 501 of 500 characters."
        );
    }

    #[test]
    fn a_draft_may_have_gaps_and_nothing_a_text_may_never_hold() {
        let button = |address: &str| Content::Button {
            line: Vec::new(),
            to: LinkTo::Address {
                address: address.to_owned(),
                values: Vec::new(),
            },
        };
        let gaps = TemplateText {
            subject: Vec::new(),
            preview: Vec::new(),
            body: Blocks::new(vec![
                Content::Text { line: Vec::new() }.into(),
                Content::List {
                    numbered: true,
                    items: vec![Vec::new()],
                }
                .into(),
                button("").into(),
                Content::Columns {
                    columns: vec![Vec::new(), Vec::new()],
                }
                .into(),
                personal("opening", 2, Vec::new()).into(),
            ]),
        };
        assert_eq!(gaps.check_draft(), Ok(()));
        assert!(gaps.check().is_err());
        assert_eq!(text_of(Vec::new()).check_draft(), Ok(()));

        let mut to_http = button("http://example.com");
        if let Content::Button { line, .. } = &mut to_http {
            *line = words("Start");
        }
        let never = [
            Content::Text {
                line: words(&"a".repeat(BLOCK_LENGTH + 1)),
            },
            to_http,
            Content::Columns {
                columns: vec![vec![paragraph("a")]],
            },
            Content::Space { height: 3 },
        ];
        for content in never {
            let text = text_of(vec![content.into()]);
            assert!(text.check_draft().is_err(), "{text:?}");
            assert_eq!(text.check_draft(), text.check());
        }
    }

    #[test]
    fn no_columns_stand_inside_a_column() {
        let two = |inner: Block| Content::Columns {
            columns: vec![vec![inner], vec![paragraph("a")]],
        };
        let inside = two(two(paragraph("a")).into());
        let (paths, sentence) = wrong(&text_of(vec![inside.into()]));
        assert_eq!(paths, ["blocks.1.columns.1.1"]);
        assert_eq!(sentence, "must have no columns inside a column");
    }

    #[test]
    fn conditions_stand_five_deep_and_no_deeper() {
        let inside = |line: Line| {
            let condition = Condition::Known(field("contact.first_name"));
            let otherwise = Vec::new();
            vec![Piece::When {
                condition,
                then: line,
                otherwise,
            }]
        };
        let deep = |depth| (0..depth).fold(words("Hi"), |line, _| inside(line));
        let text = |line| text_of(vec![Content::Text { line }.into()]);
        assert_eq!(text(deep(MAX_DEPTH)).check(), Ok(()));
        let sentence = wrong(&text(deep(MAX_DEPTH + 1))).1;
        assert_eq!(sentence, "must have at most 5 conditions inside each other");
    }

    fn personal(place: &str, sentences: u8, otherwise: Line) -> Content {
        Content::Personal(PersonalPlace {
            place: place.to_owned(),
            about: "why this fits their work".to_owned(),
            sentences,
            otherwise,
        })
    }

    #[test]
    fn a_personal_text_has_another_one_for_people_nothing_is_known_about() {
        let good = |place: &str| personal(place, 2, words("We build this for you.")).into();
        let three = text_of(vec![good("a"), good("b"), good("c")]);
        assert_eq!(three.check(), Ok(()));
        let four = text_of(vec![good("a"), good("b"), good("c"), good("d")]);
        assert_eq!(wrong(&four).0, ["blocks"]);
        let sentence = wrong_block(personal("opening", 2, Vec::new()));
        assert_eq!(
            sentence,
            "Say what stands here for people we know nothing about."
        );
        for sentences in [0, 4] {
            let sentence = wrong_block(personal("opening", sentences, words("Hi")));
            assert_eq!(sentence, "must be one to three sentences");
        }
        assert_eq!(wrong(&text_of(vec![good("a"), good("a")])).0, ["blocks.2"]);
    }

    #[test]
    fn no_words_hold_a_character_that_cannot_be_shown() {
        let one_line = "must be one line of words that can be shown";
        for hidden in ["a\nb", "a\u{0}b", "a\u{E000}1\u{E001}"] {
            let mut place = personal("opening", 2, words("Hi"));
            if let Content::Personal(place) = &mut place {
                place.about = hidden.to_owned();
            }
            assert_eq!(wrong_block(place), one_line);
            let picture = Content::Picture {
                picture: PictureId(Uuid::nil()),
                words: hidden.to_owned(),
                to: None,
            };
            assert_eq!(wrong_block(picture), one_line);
            let otherwise = Piece::Field(Field {
                field: field("contact.first_name"),
                when_empty: Some(WhenEmpty::Say(hidden.to_owned())),
                style: Style::default(),
            });
            let line = vec![otherwise];
            assert_eq!(wrong_block(Content::Text { line }), one_line);
        }
        let line = words("a\u{E001}");
        let sentence = wrong_block(Content::Text { line });
        assert_eq!(sentence, "holds a character that cannot be shown");
    }

    #[test]
    fn the_fields_of_a_text_are_named_once_each() {
        let line = vec![
            Piece::When {
                condition: Condition::IsYes(field("membership.late_welcome")),
                then: vec![Piece::Field(Field {
                    field: field("contact.first_name"),
                    when_empty: None,
                    style: Style::default(),
                })],
                otherwise: vec![Piece::Field(Field {
                    field: field("contact.first_name"),
                    when_empty: None,
                    style: Style::default(),
                })],
            },
            Piece::Words(Words {
                text: "Confirm".to_owned(),
                style: Style {
                    link: Some(LinkTo::Given(field("links.confirm"))),
                    ..Style::default()
                },
            }),
        ];
        let button = Block {
            when: Some(Condition::Known(field("contact.company"))),
            content: Content::Button {
                line: words("Start"),
                to: LinkTo::Address {
                    address: "https://example.com".to_owned(),
                    values: vec![QueryValue {
                        name: "city".to_owned(),
                        field: field("contact.city"),
                    }],
                },
            },
        };
        let text = text_of(vec![Content::Text { line }.into(), button]);
        assert_eq!(text.check(), Ok(()));
        let names: Vec<String> = text.fields().into_iter().map(String::from).collect();
        let expected = [
            "contact.city",
            "contact.company",
            "contact.first_name",
            "membership.late_welcome",
        ];
        assert_eq!(names, expected);
    }

    #[test]
    fn a_text_is_written_down_in_one_form() {
        let text = text_of(vec![
            Content::Text {
                line: vec![
                    Piece::Field(Field {
                        field: field("contact.first_name"),
                        when_empty: Some(WhenEmpty::Say("there".to_owned())),
                        style: Style::default(),
                    }),
                    Piece::Break,
                ],
            }
            .into(),
            Content::Line.into(),
        ]);
        let written = serde_json::to_value(&text).expect("JSON");
        let expected = json!({
            "subject": [{ "words": { "text": "Hello" } }],
            "body": {
                "v": "1",
                "blocks": [
                    { "content": { "text": { "line": [
                        { "field": { "field": "contact.first_name", "when_empty": { "say": "there" } } },
                        "break",
                    ] } } },
                    { "content": "line" },
                ],
            },
        });
        assert_eq!(written, expected);
        let back: TemplateText = serde_json::from_value(written).expect("a text");
        assert_eq!(back, text);
    }
}
