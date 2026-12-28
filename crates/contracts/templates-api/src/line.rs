// SPDX-License-Identifier: Apache-2.0
//! What stands in a line of text.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::check::{Wrong, is_a_mark, length};
use crate::field::FieldName;

/// How deep one condition stands inside another at most.
pub const MAX_DEPTH: usize = 5;

/// How many values one link takes at most.
const MAX_QUERY: usize = 10;

/// The longest address of a link, in characters.
const ADDRESS_LENGTH: usize = 2_000;

/// A paragraph, a heading, an item of a list: its pieces in their order.
pub type Line = Vec<Piece>;

/// One piece of a line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Piece {
    /// Written words.
    Words(Words),
    /// A place for a value of the person, the project or the list.
    Field(Field),
    /// A new line in the same paragraph.
    Break,
    /// Pieces that show only sometimes.
    When {
        /// What decides.
        condition: Condition,
        /// What shows then.
        then: Line,
        /// What shows otherwise.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        otherwise: Line,
    },
}

/// Written words.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Words {
    /// The words.
    pub text: String,
    /// How they look.
    #[serde(flatten)]
    pub style: Style,
}

/// A place for a value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Field {
    /// Which value.
    pub field: FieldName,
    /// What happens when nobody knows it. Left out as long as nobody chose. A person whose value is missing then gets no
    /// message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when_empty: Option<WhenEmpty>,
    /// How it looks.
    #[serde(flatten)]
    pub style: Style,
}

/// What happens when a value is not known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WhenEmpty {
    /// These words stand there.
    Say(String),
    /// The person gets no message.
    LeaveOut,
}

/// How words look, and where they lead.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Style {
    /// Bold.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    /// Italic.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    /// The page they open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<LinkTo>,
}

/// Where a link leads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum LinkTo {
    /// A written address, `https` or `mailto`.
    Address {
        /// The address. No value ever stands in it.
        address: String,
        /// Values put at the end of its query, the one place of a link where a value may stand.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        values: Vec<QueryValue>,
    },
    /// A link that comes with each filling, such as `links.confirm`, or [`WAY_OUT`](crate::WAY_OUT).
    Given(FieldName),
}

/// A value in the query of a link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QueryValue {
    /// The name in the query.
    pub name: String,
    /// Which value.
    pub field: FieldName,
}

/// When something shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Condition {
    /// The value is known. A "no" is like a value nobody knows, so a text can ask for either in the same way.
    Known(FieldName),
    /// The value is not known, or it is a "no".
    NotKnown(FieldName),
    /// The value is yes.
    IsYes(FieldName),
}

impl Condition {
    /// The field it asks for.
    #[must_use]
    pub const fn field(&self) -> &FieldName {
        match self {
            Self::Known(field) | Self::NotKnown(field) | Self::IsYes(field) => field,
        }
    }
}

/// Which pieces a line may have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Allows {
    /// Everything.
    Everything,
    /// No link: the whole line leads somewhere already.
    NoLink,
    /// Words, fields and conditions: a subject.
    PlainWords,
}

/// Whether something would be read in this line, at least for some people.
pub(crate) fn says_something(line: &[Piece]) -> bool {
    line.iter().any(|piece| match piece {
        Piece::Words(words) => !words.text.trim().is_empty(),
        Piece::Field(_) => true,
        Piece::Break => false,
        Piece::When {
            then, otherwise, ..
        } => says_something(then) || says_something(otherwise),
    })
}

/// How many characters a person wrote into this line.
pub(crate) fn written(line: &[Piece]) -> usize {
    let of_piece = |piece: &Piece| match piece {
        Piece::Words(words) => length(&words.text),
        Piece::Field(field) => match &field.when_empty {
            Some(WhenEmpty::Say(text)) => length(text),
            _ => 0,
        },
        Piece::Break => 1,
        Piece::When {
            then, otherwise, ..
        } => written(then) + written(otherwise),
    };
    line.iter().map(of_piece).sum()
}

pub(crate) fn check_line(line: &[Piece], allows: Allows, path: &str, wrong: &mut Wrong) {
    check_at(line, allows, path, 0, wrong);
}

fn check_at(line: &[Piece], allows: Allows, path: &str, depth: usize, wrong: &mut Wrong) {
    if depth > MAX_DEPTH {
        let sentence = format!("must have at most {MAX_DEPTH} conditions inside each other");
        wrong.add(path, sentence);
        return;
    }
    for piece in line {
        match piece {
            Piece::Words(words) => {
                if words.text.chars().any(char::is_control) {
                    wrong.add(path, "must have its new lines as pieces of their own");
                }
                if words.text.contains(is_a_mark) {
                    wrong.add(path, "holds a character that cannot be shown");
                }
                check_style(&words.style, allows, path, wrong);
            }
            Piece::Field(field) => {
                if let Some(WhenEmpty::Say(words)) = &field.when_empty {
                    wrong.one_line(path, words);
                }
                check_style(&field.style, allows, path, wrong);
            }
            Piece::Break if allows == Allows::PlainWords => {
                wrong.add(path, "must be one line");
            }
            Piece::Break => {}
            Piece::When {
                then, otherwise, ..
            } => {
                check_at(then, allows, path, depth + 1, wrong);
                check_at(otherwise, allows, path, depth + 1, wrong);
            }
        }
    }
}

fn check_style(style: &Style, allows: Allows, path: &str, wrong: &mut Wrong) {
    let is_plain = *style == Style::default();
    if allows == Allows::PlainWords && !is_plain {
        wrong.add(path, "must be plain words");
        return;
    }
    let Some(link) = &style.link else { return };
    if allows == Allows::NoLink {
        wrong.add(path, "must have no link inside another");
        return;
    }
    link.check(path, wrong);
}

impl LinkTo {
    pub(crate) fn check(&self, path: &str, wrong: &mut Wrong) {
        let Self::Address { address, values } = self else {
            return;
        };
        if address.is_empty() {
            wrong.missing(path, NO_LINK);
        } else if length(address) > ADDRESS_LENGTH || !is_link(address) {
            wrong.add(path, NO_LINK);
        }
        let is_name = |name: &str| {
            let is_letter = |byte: u8| byte.is_ascii_alphanumeric() || b"_-.".contains(&byte);
            (1..=60).contains(&name.len()) && name.bytes().all(is_letter)
        };
        if values.len() > MAX_QUERY || !values.iter().all(|value| is_name(&value.name)) {
            wrong.add(path, "must have names of letters and digits in its query");
        }
        if !values.is_empty() && address.starts_with("mailto:") {
            wrong.add(path, "must have no value in a mail address");
        }
    }

    pub(crate) fn fields(&self, found: &mut BTreeSet<FieldName>) {
        if let Self::Address { values, .. } = self {
            found.extend(values.iter().map(|value| value.field.clone()));
        }
    }
}

/// What a link has to be.
pub(crate) const NO_LINK: &str = "must be a link that starts with https:// or mailto:";

/// Whether this is a link a message may hold. It has to be written in full: a browser reads much more as a link.
pub(crate) fn is_link(address: &str) -> bool {
    let is_clean =
        |one: char| !one.is_whitespace() && !one.is_control() && !"<>\"'`\\".contains(one);
    if !address.chars().all(is_clean) {
        return false;
    }
    if let Some(mailbox) = address.strip_prefix("mailto:") {
        let mailbox = mailbox.split('?').next().unwrap_or_default();
        let parts = mailbox.split_once('@');
        return parts.is_some_and(|(name, host)| !name.is_empty() && host.contains('.'));
    }
    let read = address.starts_with("https://").then(|| Url::parse(address));
    let Some(Ok(read)) = read else { return false };
    read.host_str().is_some() && read.username().is_empty() && read.password().is_none()
}

/// The fields of a line: those it shows, those that decide and those in the query of its links.
pub(crate) fn fields_of(line: &[Piece], found: &mut BTreeSet<FieldName>) {
    let of_style = |style: &Style, found: &mut BTreeSet<FieldName>| {
        if let Some(link) = &style.link {
            link.fields(found);
        }
    };
    for piece in line {
        match piece {
            Piece::Words(words) => of_style(&words.style, found),
            Piece::Field(field) => {
                found.insert(field.field.clone());
                of_style(&field.style, found);
            }
            Piece::Break => {}
            Piece::When {
                condition,
                then,
                otherwise,
            } => {
                found.insert(condition.field().clone());
                fields_of(then, found);
                fields_of(otherwise, found);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_https_or_mailto() {
        for good in [
            "https://example.com",
            "https://example.com/start?from=mail#top",
            "mailto:help@example.com",
            "mailto:help@example.com?subject=Hello",
        ] {
            assert!(is_link(good), "{good}");
        }
        for wrong in [
            "",
            "example.com",
            "http://example.com",
            "HTTPS://example.com",
            "https:example.com",
            "https://",
            "https://ada@example.com",
            "https://example.com/a b",
            "https://example.com/\"onclick",
            "javascript:alert(1)",
            "data:text/html,x",
            "//example.com",
            "mailto:help",
            "mailto:@example.com",
        ] {
            assert!(!is_link(wrong), "{wrong}");
        }
    }
}
