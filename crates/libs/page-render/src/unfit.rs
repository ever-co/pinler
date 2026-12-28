// SPDX-License-Identifier: Apache-2.0
//! What stands in a text and cannot stand on a page.

use ever_pinler_templates_api::{Block, Blocks, Content, FieldName, LinkTo, Piece};

use crate::link::address;

/// Something a page cannot show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unfit {
    /// It depends on a person, and nobody knows who reads: a value, a condition, or a place for a personal text.
    AboutAPerson {
        /// Where it stands, as `3.columns.1.2`, counted from 1.
        place: String,
        /// The value it needs. A personal text needs none by name.
        field: Option<FieldName>,
    },
    /// A link or a button leads neither to `https`, nor to a mail address, nor to a place on the page.
    Link {
        /// Where it stands.
        place: String,
        /// The address.
        address: String,
    },
}

/// Everything in this text that a page cannot show, from top to bottom.
#[must_use]
pub fn unfit(text: &Blocks) -> Vec<Unfit> {
    let mut found = Vec::new();
    of_blocks(&text.blocks, "", &mut found);
    found
}

fn of_blocks(blocks: &[Block], before: &str, found: &mut Vec<Unfit>) {
    for (index, block) in blocks.iter().enumerate() {
        let place = format!("{before}{}", index + 1);
        if let Some(when) = &block.when {
            about(&place, Some(when.field()), found);
        }
        of_content(&block.content, &place, found);
    }
}

fn of_content(content: &Content, place: &str, found: &mut Vec<Unfit>) {
    match content {
        Content::Heading { line, .. } | Content::Text { line } | Content::Quote { line } => {
            of_line(line, place, found);
        }
        Content::List { items, .. } => {
            for item in items {
                of_line(item, place, found);
            }
        }
        Content::Button { line, to } => {
            of_line(line, place, found);
            of_link(to, place, found);
        }
        Content::Picture { to, .. } => {
            if let Some(to) = to {
                of_link(to, place, found);
            }
        }
        Content::Line | Content::Space { .. } => {}
        Content::Columns { columns } => {
            for (index, column) in columns.iter().enumerate() {
                of_blocks(column, &format!("{place}.columns.{}.", index + 1), found);
            }
        }
        Content::Personal(_) => about(place, None, found),
    }
}

fn of_line(line: &[Piece], place: &str, found: &mut Vec<Unfit>) {
    for piece in line {
        match piece {
            Piece::Words(words) => {
                if let Some(link) = &words.style.link {
                    of_link(link, place, found);
                }
            }
            Piece::Field(field) => about(place, Some(&field.field), found),
            Piece::Break => {}
            Piece::When {
                condition,
                then,
                otherwise,
            } => {
                about(place, Some(condition.field()), found);
                of_line(then, place, found);
                of_line(otherwise, place, found);
            }
        }
    }
}

fn of_link(to: &LinkTo, place: &str, found: &mut Vec<Unfit>) {
    match to {
        LinkTo::Given(field) => about(place, Some(field), found),
        LinkTo::Address {
            address: written,
            values,
        } => {
            if address(to).is_none() {
                found.push(Unfit::Link {
                    place: place.to_owned(),
                    address: written.clone(),
                });
            }
            for value in values {
                about(place, Some(&value.field), found);
            }
        }
    }
}

fn about(place: &str, field: Option<&FieldName>, found: &mut Vec<Unfit>) {
    let one = Unfit::AboutAPerson {
        place: place.to_owned(),
        field: field.cloned(),
    };
    if !found.contains(&one) {
        found.push(one);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn what_depends_on_a_person_is_named_with_its_place() {
        let text: Blocks = serde_json::from_value(json!({ "v": "1", "blocks": [
            { "content": { "text": { "line": [
                { "words": { "text": "Hello " } },
                { "field": { "field": "contact.first_name" } },
                { "words": { "text": "see", "link": { "address": { "address": "http://acme.example" } } } },
            ] } } },
            { "when": { "known": "contact.plan" }, "content": "line" },
            { "content": { "columns": { "columns": [
                [{ "content": { "button": {
                    "line": [{ "words": { "text": "Go" } }],
                    "to": { "given": "links.confirm" },
                } } }],
                [{ "content": { "button": {
                    "line": [{ "words": { "text": "To the form" } }],
                    "to": { "address": { "address": "#form" } },
                } } }],
            ] } } },
        ] }))
        .expect("blocks");
        let about = |place: &str, field: &str| Unfit::AboutAPerson {
            place: place.to_owned(),
            field: Some(FieldName::parse(field).expect("a field")),
        };
        let link = Unfit::Link {
            place: "1".to_owned(),
            address: "http://acme.example".to_owned(),
        };
        let expected = [
            about("1", "contact.first_name"),
            link,
            about("2", "contact.plan"),
            about("3.columns.1.1", "links.confirm"),
        ];
        assert_eq!(unfit(&text), expected);
    }
}
