// SPDX-License-Identifier: Apache-2.0
//! The words of a text as the API takes and answers them: a list of blocks, each made of lines, each made of pieces.
//!
//! The same editor writes the texts of several modules, so their operations take the same words. They become a
//! [`TemplateText`], which is checked there, and come back from it as they were.
//!
//! A module whose texts have no subject, such as the page of a form, takes a list of [`BlockView`].

use ever_pinler_templates_api::{
    Block, Blocks, Condition, Content, Field, FieldName, HeadingSize, Line, LinkTo, PersonalPlace,
    PictureId, Piece, QueryValue, Style, TemplateText, WhenEmpty, Words,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// The words of a text in one language. Lengths are counted as a browser counts them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = TemplateWords)]
pub struct WordsView {
    /// The subject, up to 200 characters: words, fields and conditions, without links and bold.
    subject: Vec<PieceView>,
    /// What a mail program shows beside the subject, up to 200 characters. It may be empty.
    #[serde(default)]
    preview: Vec<PieceView>,
    /// The text from top to bottom, up to 200 blocks.
    blocks: Vec<BlockView>,
}

/// One block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = TemplateBlock)]
pub struct BlockView {
    /// When it shows. Always, when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    when: Option<ConditionView>,
    content: ContentView,
}

/// What a block is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[schema(as = TemplateBlockContent)]
enum ContentView {
    /// A heading.
    Heading {
        size: SizeView,
        line: Vec<PieceView>,
    },
    /// A paragraph.
    Text { line: Vec<PieceView> },
    /// A list.
    List {
        /// Whether it counts its items.
        numbered: bool,
        items: Vec<Vec<PieceView>>,
    },
    /// A quote.
    Quote { line: Vec<PieceView> },
    /// A button.
    Button {
        /// What stands on it, without a link of its own.
        line: Vec<PieceView>,
        to: LinkView,
    },
    /// A picture of the project.
    Picture {
        picture: Uuid,
        /// What it shows, for whoever does not see it. Empty when it only decorates.
        words: String,
        /// The page it opens.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schema(nullable = false)]
        to: Option<LinkView>,
    },
    /// A line across.
    Line,
    /// Empty space.
    Space {
        /// In pixels.
        #[schema(minimum = 4, maximum = 96)]
        height: u8,
    },
    /// Two or three columns beside each other. No columns stand inside a column.
    Columns {
        #[schema(no_recursion)]
        columns: Vec<Vec<BlockView>>,
    },
    /// A place for sentences written for one person.
    Personal {
        /// Its name in this text, such as opening.
        place: String,
        /// What the sentences should be about.
        about: String,
        /// How many sentences at most.
        #[schema(minimum = 1, maximum = 3)]
        sentences: u8,
        /// What stands here for people nothing is known about.
        otherwise: Vec<PieceView>,
    },
}

/// How large a heading is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = TemplateHeadingSize)]
enum SizeView {
    /// The title of the text.
    Large,
    /// The title of a part.
    Small,
}

/// One piece of a line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[schema(as = TemplatePiece)]
enum PieceView {
    /// Written words.
    Words {
        text: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        bold: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        italic: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schema(nullable = false)]
        link: Option<LinkView>,
    },
    /// A place for a value of the person, the project or the audience.
    Field {
        #[schema(value_type = String, pattern = r"^[a-z][a-z0-9]*([_-][a-z0-9]+)*(\.[a-z0-9]+([_-][a-z0-9]+)*){1,2}$")]
        field: FieldName,
        /// What happens when nobody knows the value. As long as nobody chose, such a person gets no message.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schema(nullable = false)]
        when_empty: Option<WhenEmptyView>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        bold: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        italic: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schema(nullable = false)]
        link: Option<LinkView>,
    },
    /// A new line in the same paragraph.
    Break,
    /// Pieces that show only sometimes. Up to five stand inside each other.
    When {
        condition: ConditionView,
        #[schema(no_recursion)]
        then: Vec<PieceView>,
        /// What shows otherwise.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        #[schema(no_recursion)]
        otherwise: Vec<PieceView>,
    },
}

/// What happens when a value is not known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[schema(as = TemplateFieldWhenEmpty)]
enum WhenEmptyView {
    /// These words stand there.
    Say { words: String },
    /// The person gets no message.
    LeaveOut,
}

/// Where a link leads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[schema(as = TemplateLink)]
enum LinkView {
    /// A written address, https or mailto.
    Address {
        address: String,
        /// Values put at the end of its query, the one place of a link where a value may stand.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        values: Vec<QueryValueView>,
    },
    /// A link that comes with each message, such as links.confirm.
    Given {
        #[schema(value_type = String, pattern = r"^[a-z][a-z0-9]*([_-][a-z0-9]+)*(\.[a-z0-9]+([_-][a-z0-9]+)*){1,2}$")]
        field: FieldName,
    },
}

/// A value in the query of a link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = TemplateLinkValue)]
struct QueryValueView {
    /// The name in the query.
    name: String,
    #[schema(value_type = String, pattern = r"^[a-z][a-z0-9]*([_-][a-z0-9]+)*(\.[a-z0-9]+([_-][a-z0-9]+)*){1,2}$")]
    field: FieldName,
}

/// When something shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = TemplateCondition)]
struct ConditionView {
    #[schema(value_type = String, pattern = r"^[a-z][a-z0-9]*([_-][a-z0-9]+)*(\.[a-z0-9]+([_-][a-z0-9]+)*){1,2}$")]
    field: FieldName,
    is: AnswerView,
}

/// What a condition asks of its field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = TemplateConditionAnswer)]
enum AnswerView {
    Known,
    NotKnown,
    Yes,
}

impl From<TemplateText> for WordsView {
    fn from(text: TemplateText) -> Self {
        Self {
            subject: each(text.subject),
            preview: each(text.preview),
            blocks: each(text.body.blocks),
        }
    }
}

impl From<WordsView> for TemplateText {
    fn from(words: WordsView) -> Self {
        Self {
            subject: each(words.subject),
            preview: each(words.preview),
            body: Blocks::new(each(words.blocks)),
        }
    }
}

fn each<A, B: From<A>>(all: Vec<A>) -> Vec<B> {
    all.into_iter().map(B::from).collect()
}

fn lines<A, B: From<A>>(all: Vec<Vec<A>>) -> Vec<Vec<B>> {
    all.into_iter().map(each).collect()
}

impl From<Block> for BlockView {
    fn from(block: Block) -> Self {
        Self {
            when: block.when.map(Into::into),
            content: block.content.into(),
        }
    }
}

impl From<BlockView> for Block {
    fn from(block: BlockView) -> Self {
        Self {
            when: block.when.map(Into::into),
            content: block.content.into(),
        }
    }
}

impl From<Content> for ContentView {
    fn from(content: Content) -> Self {
        match content {
            Content::Heading { size, line } => Self::Heading {
                size: match size {
                    HeadingSize::Large => SizeView::Large,
                    HeadingSize::Small => SizeView::Small,
                },
                line: each(line),
            },
            Content::Text { line } => Self::Text { line: each(line) },
            Content::List { numbered, items } => Self::List {
                numbered,
                items: lines(items),
            },
            Content::Quote { line } => Self::Quote { line: each(line) },
            Content::Button { line, to } => Self::Button {
                line: each(line),
                to: to.into(),
            },
            Content::Picture { picture, words, to } => Self::Picture {
                picture: picture.0,
                words,
                to: to.map(Into::into),
            },
            Content::Line => Self::Line,
            Content::Space { height } => Self::Space { height },
            Content::Columns { columns } => Self::Columns {
                columns: lines(columns),
            },
            Content::Personal(personal) => Self::Personal {
                place: personal.place,
                about: personal.about,
                sentences: personal.sentences,
                otherwise: each(personal.otherwise),
            },
        }
    }
}

impl From<ContentView> for Content {
    fn from(content: ContentView) -> Self {
        match content {
            ContentView::Heading { size, line } => Self::Heading {
                size: match size {
                    SizeView::Large => HeadingSize::Large,
                    SizeView::Small => HeadingSize::Small,
                },
                line: each(line),
            },
            ContentView::Text { line } => Self::Text { line: each(line) },
            ContentView::List { numbered, items } => Self::List {
                numbered,
                items: lines(items),
            },
            ContentView::Quote { line } => Self::Quote { line: each(line) },
            ContentView::Button { line, to } => Self::Button {
                line: each(line),
                to: to.into(),
            },
            ContentView::Picture { picture, words, to } => Self::Picture {
                picture: PictureId(picture),
                words,
                to: to.map(Into::into),
            },
            ContentView::Line => Self::Line,
            ContentView::Space { height } => Self::Space { height },
            ContentView::Columns { columns } => Self::Columns {
                columns: lines(columns),
            },
            ContentView::Personal {
                place,
                about,
                sentences,
                otherwise,
            } => Self::Personal(PersonalPlace {
                place,
                about,
                sentences,
                otherwise: each(otherwise),
            }),
        }
    }
}

impl From<Piece> for PieceView {
    fn from(piece: Piece) -> Self {
        match piece {
            Piece::Words(Words { text, style }) => Self::Words {
                text,
                bold: style.bold,
                italic: style.italic,
                link: style.link.map(Into::into),
            },
            Piece::Field(Field {
                field,
                when_empty,
                style,
            }) => Self::Field {
                field,
                when_empty: when_empty.map(|when_empty| match when_empty {
                    WhenEmpty::Say(words) => WhenEmptyView::Say { words },
                    WhenEmpty::LeaveOut => WhenEmptyView::LeaveOut,
                }),
                bold: style.bold,
                italic: style.italic,
                link: style.link.map(Into::into),
            },
            Piece::Break => Self::Break,
            Piece::When {
                condition,
                then,
                otherwise,
            } => Self::When {
                condition: condition.into(),
                then: each(then),
                otherwise: each(otherwise),
            },
        }
    }
}

impl From<PieceView> for Piece {
    fn from(piece: PieceView) -> Self {
        let style = |bold, italic, link: Option<LinkView>| Style {
            bold,
            italic,
            link: link.map(Into::into),
        };
        match piece {
            PieceView::Words {
                text,
                bold,
                italic,
                link,
            } => Self::Words(Words {
                text,
                style: style(bold, italic, link),
            }),
            PieceView::Field {
                field,
                when_empty,
                bold,
                italic,
                link,
            } => Self::Field(Field {
                field,
                when_empty: when_empty.map(|when_empty| match when_empty {
                    WhenEmptyView::Say { words } => WhenEmpty::Say(words),
                    WhenEmptyView::LeaveOut => WhenEmpty::LeaveOut,
                }),
                style: style(bold, italic, link),
            }),
            PieceView::Break => Self::Break,
            PieceView::When {
                condition,
                then,
                otherwise,
            } => {
                let then: Line = each(then);
                Self::When {
                    condition: condition.into(),
                    then,
                    otherwise: each(otherwise),
                }
            }
        }
    }
}

impl From<LinkTo> for LinkView {
    fn from(link: LinkTo) -> Self {
        match link {
            LinkTo::Address { address, values } => Self::Address {
                address,
                values: values
                    .into_iter()
                    .map(|QueryValue { name, field }| QueryValueView { name, field })
                    .collect(),
            },
            LinkTo::Given(field) => Self::Given { field },
        }
    }
}

impl From<LinkView> for LinkTo {
    fn from(link: LinkView) -> Self {
        match link {
            LinkView::Address { address, values } => Self::Address {
                address,
                values: values
                    .into_iter()
                    .map(|QueryValueView { name, field }| QueryValue { name, field })
                    .collect(),
            },
            LinkView::Given { field } => Self::Given(field),
        }
    }
}

impl From<Condition> for ConditionView {
    fn from(condition: Condition) -> Self {
        let (field, is) = match condition {
            Condition::Known(field) => (field, AnswerView::Known),
            Condition::NotKnown(field) => (field, AnswerView::NotKnown),
            Condition::IsYes(field) => (field, AnswerView::Yes),
        };
        Self { field, is }
    }
}

impl From<ConditionView> for Condition {
    fn from(condition: ConditionView) -> Self {
        let field = condition.field;
        match condition.is {
            AnswerView::Known => Self::Known(field),
            AnswerView::NotKnown => Self::NotKnown(field),
            AnswerView::Yes => Self::IsYes(field),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn every_kind_of_block_and_piece_comes_back_as_it_was() {
        let field = |name: &str| json!({ "kind": "field", "field": name });
        let address = json!({
            "kind": "address",
            "address": "https://example.com/start",
            "values": [{ "name": "plan", "field": "contact.plan" }],
        });
        let given = json!({ "kind": "given", "field": "links.confirm" });
        let known = |is: &str| json!({ "field": "contact.plan", "is": is });
        let line = json!([
            { "kind": "words", "text": "Hello ", "bold": true, "link": address },
            { "kind": "field", "field": "contact.name", "whenEmpty": { "kind": "say", "words": "you" }, "italic": true },
            { "kind": "field", "field": "contact.city", "whenEmpty": { "kind": "leave-out" } },
            { "kind": "break" },
            { "kind": "when", "condition": known("known"), "then": [field("contact.plan")], "otherwise": [{ "kind": "break" }] },
            { "kind": "when", "condition": known("not-known"), "then": [{ "kind": "break" }] },
        ]);
        let block = |content: serde_json::Value| json!({ "content": content });
        let picture = "00000000-0000-4000-8000-000000000001";
        let words = json!({
            "subject": [{ "kind": "words", "text": "Welcome" }],
            "preview": [field("contact.name")],
            "blocks": [
                { "when": known("yes"), "content": { "kind": "heading", "size": "large", "line": line } },
                block(json!({ "kind": "heading", "size": "small", "line": [] })),
                block(json!({ "kind": "text", "line": line })),
                block(json!({ "kind": "list", "numbered": true, "items": [line, []] })),
                block(json!({ "kind": "quote", "line": line })),
                block(json!({ "kind": "button", "line": [{ "kind": "words", "text": "Start" }], "to": given })),
                block(json!({ "kind": "picture", "picture": picture, "words": "A boat", "to": address })),
                block(json!({ "kind": "picture", "picture": picture, "words": "" })),
                block(json!({ "kind": "line" })),
                block(json!({ "kind": "space", "height": 24 })),
                block(json!({ "kind": "columns", "columns": [[block(json!({ "kind": "line" }))], []] })),
                block(json!({ "kind": "personal", "place": "opening", "about": "Their boat", "sentences": 2, "otherwise": line })),
            ],
        });
        let read: WordsView = serde_json::from_value(words.clone()).expect("the words");
        let text = TemplateText::from(read.clone());
        assert_eq!(text.body.blocks.len(), 12);
        let again = WordsView::from(text);
        assert_eq!(again, read);
        assert_eq!(serde_json::to_value(again).expect("JSON"), words);
    }

    #[test]
    fn a_word_the_api_does_not_know_is_refused() {
        for unknown in [
            json!({ "subject": [], "blocks": [], "colour": "red" }),
            json!({ "subject": [], "blocks": [{ "content": { "kind": "video" } }] }),
            json!({ "subject": [{ "kind": "words", "text": "Hello", "size": 3 }], "blocks": [] }),
            json!({ "subject": [{ "kind": "field", "field": "Name" }], "blocks": [] }),
        ] {
            let read = serde_json::from_value::<WordsView>(unknown.clone());
            assert!(read.is_err(), "{unknown}");
        }
    }
}
