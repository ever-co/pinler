// SPDX-License-Identifier: Apache-2.0
//! The message one person gets, ready to be sent.

use ever_pinler_approvals_api::{Fingerprint, PurposeKind};
use ever_pinler_core::language::Language;
use ever_pinler_core::problem::Problem;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::check::Wrong;
use crate::line::{NO_LINK, is_link};
use crate::text::{PREVIEW_LENGTH, SUBJECT_LENGTH};
use crate::version::VersionId;

/// How large the HTML is at most, in bytes.
pub const HTML_BYTES: usize = 500 * 1024;

/// How large the plain text is at most, in bytes.
pub const TEXT_BYTES: usize = 200 * 1024;

/// A piece of a finished text: words that are ready, or the number of a link whose address is put there right before the
/// send. A value of a person is always inside words, so it can never pass for a link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Part {
    /// The number of a link, from 1.
    Link(u16),
    /// Words, or HTML that is ready.
    Ready(String),
}

/// A link of a finished message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NumberedLink {
    /// Where it leads.
    pub goes_to: GoesTo,
}

/// Where a link of a finished message leads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum GoesTo {
    /// A page or a mail address.
    Page {
        /// The address.
        address: String,
        /// Whether a value of the person stands in its query. It then says who pressed it, so it is not counted.
        holds_a_value: bool,
    },
    /// A page where whoever holds the link acts as this person. It is never counted.
    LetsIn {
        /// The address.
        address: String,
    },
    /// The page where they leave the list. Whoever sends knows its address.
    WayOut,
}

impl NumberedLink {
    /// Whether a press on it may be counted.
    #[must_use]
    pub fn is_counted(&self) -> bool {
        matches!(&self.goes_to, GoesTo::Page { address, holds_a_value: false } if address.starts_with("https://"))
    }
}

/// What a finished message is made of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MessageParts {
    /// The subject.
    pub subject: String,
    /// What a mail program shows beside the subject.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub preview: String,
    /// The plain text.
    pub text: Vec<Part>,
    /// The HTML. It says the same.
    pub html: Vec<Part>,
    /// The links, in the order of their numbers.
    #[serde(default)]
    pub links: Vec<NumberedLink>,
    /// The kind of its footer. In a message made of a version, that footer counts, and it is part of the mark. The footer of
    /// a sender is for messages somebody typed.
    pub footer: PurposeKind,
    /// The mark of the text it was made of.
    pub mark: Fingerprint,
    /// The version it was made of. Left out for a message somebody typed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<VersionId>,
    /// The language it is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
}

/// A message that is ready for one person.
///
/// Only the library `message-render` makes one, so no module hands its own HTML to a send. Nobody can write one down, and
/// nobody can change the words of one and keep its mark:
///
/// ```compile_fail,E0423
/// # use ever_pinler_templates_api::{FinishedMessage, MessageParts};
/// # fn made(parts: MessageParts) -> FinishedMessage {
/// FinishedMessage(parts)
/// # }
/// ```
///
/// ```compile_fail,E0277
/// # use ever_pinler_templates_api::{FinishedMessage, MessageParts};
/// # fn made(parts: MessageParts) -> FinishedMessage {
/// parts.try_into().unwrap()
/// # }
/// ```
///
/// It can be read back from JSON, because it waits in a table until it is sent. So this guards against mistakes and is no
/// lock: whoever can write that table could change the words and keep the mark. `delivery` marks what it stores with a key
/// of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "Stored", into = "Stored")]
pub struct FinishedMessage(MessageParts);

/// The parts as JSON holds them. This type stays in here, so that JSON is the one way from parts to a message that others
/// have.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
struct Stored(MessageParts);

impl FinishedMessage {
    /// The message of these parts. For the library `message-render` alone: `check-proof-makers.mjs` holds the list.
    pub fn from_parts(parts: MessageParts) -> Result<Self, Problem> {
        let mut wrong = Wrong::default();
        for (path, line, most) in [
            ("subject", &parts.subject, SUBJECT_LENGTH),
            ("preview", &parts.preview, PREVIEW_LENGTH),
        ] {
            // The last two begin a new line too, and do not count as control characters.
            let is_a_break = |one: char| one.is_control() || matches!(one, '\u{2028}' | '\u{2029}');
            if line.chars().any(is_a_break) {
                wrong.add(path, "must be one line");
            }
            wrong.length(path, line, most);
        }
        if parts.subject.trim().is_empty() {
            wrong.add("subject", "must not be empty");
        }
        check_parts("text", &parts.text, &parts.links, TEXT_BYTES, &mut wrong);
        check_parts("html", &parts.html, &parts.links, HTML_BYTES, &mut wrong);
        for (index, link) in parts.links.iter().enumerate() {
            let (GoesTo::Page { address, .. } | GoesTo::LetsIn { address }) = &link.goes_to else {
                continue;
            };
            if !is_link(address) {
                wrong.add(&format!("links.{}", index + 1), NO_LINK);
            }
        }
        wrong.finish()?;
        Ok(Self(parts))
    }

    /// Everything it is made of.
    #[must_use]
    pub const fn parts(&self) -> &MessageParts {
        &self.0
    }

    /// Whether it has a way to leave the list.
    #[must_use]
    pub fn has_a_way_out(&self) -> bool {
        let mut links = self.0.links.iter();
        links.any(|link| link.goes_to == GoesTo::WayOut)
    }

    /// The plain text, with the address that `address` gives for each link.
    pub fn text(&self, address: impl Fn(u16, &NumberedLink) -> String) -> String {
        self.put_together(&self.0.text, address)
    }

    /// The HTML, with the address that `address` gives for each link. It is escaped here for the attribute it stands in.
    pub fn html(&self, address: impl Fn(u16, &NumberedLink) -> String) -> String {
        self.put_together(&self.0.html, |number, link| escaped(&address(number, link)))
    }

    fn put_together(
        &self,
        parts: &[Part],
        address: impl Fn(u16, &NumberedLink) -> String,
    ) -> String {
        let mut whole = String::new();
        for part in parts {
            match part {
                Part::Ready(ready) => whole.push_str(ready),
                Part::Link(number) => {
                    if let Some(link) = numbered(&self.0.links, *number) {
                        whole.push_str(&address(*number, link));
                    }
                }
            }
        }
        whole
    }
}

impl TryFrom<Stored> for FinishedMessage {
    type Error = Problem;

    fn try_from(Stored(parts): Stored) -> Result<Self, Problem> {
        Self::from_parts(parts)
    }
}

impl From<FinishedMessage> for Stored {
    fn from(FinishedMessage(parts): FinishedMessage) -> Self {
        Self(parts)
    }
}

fn numbered(links: &[NumberedLink], number: u16) -> Option<&NumberedLink> {
    let index = usize::from(number).checked_sub(1)?;
    links.get(index)
}

fn check_parts(path: &str, parts: &[Part], links: &[NumberedLink], most: usize, wrong: &mut Wrong) {
    let mut bytes = 0;
    for part in parts {
        match part {
            Part::Ready(ready) => bytes += ready.len(),
            Part::Link(number) if numbered(links, *number).is_none() => {
                wrong.add(path, format!("names a link that is not there: {number}"));
            }
            Part::Link(_) => {}
        }
    }
    if bytes == 0 {
        wrong.add(path, "must not be empty");
    }
    if bytes > most {
        wrong.add(path, format!("must be at most {} KB", most / 1024));
    }
}

fn escaped(address: &str) -> String {
    let address = address.replace('&', "&amp;").replace('"', "&quot;");
    address.replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn page(address: &str, holds_a_value: bool) -> NumberedLink {
        NumberedLink {
            goes_to: GoesTo::Page {
                address: address.to_owned(),
                holds_a_value,
            },
        }
    }

    fn ready(text: &str) -> Part {
        Part::Ready(text.to_owned())
    }

    fn parts() -> MessageParts {
        MessageParts {
            subject: "Hello".to_owned(),
            preview: String::new(),
            text: vec![
                ready("Start: "),
                Part::Link(1),
                ready(" Leave: "),
                Part::Link(2),
            ],
            html: vec![ready("<a href=\""), Part::Link(1), ready("\">Start</a>")],
            links: vec![
                page("https://example.com/start", false),
                NumberedLink {
                    goes_to: GoesTo::WayOut,
                },
            ],
            footer: PurposeKind::Marketing,
            mark: Fingerprint::parse("a".repeat(64)).expect("a fingerprint"),
            version: None,
            language: None,
        }
    }

    fn wrong(parts: MessageParts) -> Vec<String> {
        let problem = FinishedMessage::from_parts(parts).expect_err("refused");
        problem.errors.into_iter().map(|one| one.path).collect()
    }

    #[test]
    fn the_address_of_a_link_is_put_in_right_before_the_send() {
        let message = FinishedMessage::from_parts(parts()).expect("a message");
        assert!(message.has_a_way_out());
        let address =
            |number: u16, _: &NumberedLink| format!("https://go.example.com/?a={number}&b=\"");
        let text = message.text(address);
        assert_eq!(
            text,
            "Start: https://go.example.com/?a=1&b=\" Leave: https://go.example.com/?a=2&b=\""
        );
        let html = message.html(address);
        assert_eq!(
            html,
            "<a href=\"https://go.example.com/?a=1&amp;b=&quot;\">Start</a>"
        );
    }

    #[test]
    fn only_a_page_that_says_nothing_of_the_person_is_counted() {
        assert!(page("https://example.com", false).is_counted());
        assert!(!page("https://example.com?city=Porto", true).is_counted());
        assert!(!page("mailto:help@example.com", false).is_counted());
        let address = "https://example.com/confirm/x".to_owned();
        for goes_to in [GoesTo::LetsIn { address }, GoesTo::WayOut] {
            assert!(!NumberedLink { goes_to }.is_counted());
        }
    }

    #[test]
    fn a_message_is_refused_at_each_of_its_limits() {
        let with = |change: fn(&mut MessageParts)| {
            let mut parts = parts();
            change(&mut parts);
            parts
        };
        let full = with(|parts| {
            parts.subject = "a".repeat(SUBJECT_LENGTH);
            parts.preview = "a".repeat(PREVIEW_LENGTH);
            parts.text = vec![ready(&"a".repeat(TEXT_BYTES))];
            parts.html = vec![ready(&"a".repeat(HTML_BYTES))];
        });
        assert!(FinishedMessage::from_parts(full).is_ok());
        let over = with(|parts| {
            parts.subject = "a".repeat(SUBJECT_LENGTH + 1);
            parts.preview = "a".repeat(PREVIEW_LENGTH + 1);
            parts.text = vec![ready(&"a".repeat(TEXT_BYTES + 1))];
            parts.html = vec![ready(&"a".repeat(HTML_BYTES + 1))];
        });
        assert_eq!(wrong(over), ["subject", "preview", "text", "html"]);
        for two_lines in ["Hello\r\nBcc: tom.berg@example.com", "Hello\u{2028}Ada"] {
            let mut parts = parts();
            parts.subject = two_lines.to_owned();
            assert_eq!(wrong(parts), ["subject"], "{two_lines:?}");
        }
        for number in [0, 3] {
            let mut parts = parts();
            parts.text.push(Part::Link(number));
            assert_eq!(wrong(parts), ["text"]);
        }
        let elsewhere = with(|parts| parts.links[0] = page("javascript:alert(1)", false));
        assert_eq!(wrong(elsewhere), ["links.1"]);
        let empty = with(|parts| {
            parts.text.clear();
            parts.html.clear();
        });
        assert_eq!(wrong(empty), ["text", "html"]);
    }

    #[test]
    fn a_message_read_from_json_is_checked_again() {
        let message = FinishedMessage::from_parts(parts()).expect("a message");
        let written = serde_json::to_value(&message).expect("JSON");
        assert_eq!(written["text"], json!(["Start: ", 1, " Leave: ", 2]));
        let back: FinishedMessage = serde_json::from_value(written.clone()).expect("a message");
        assert_eq!(back, message);
        let mut changed = written;
        changed["links"] = json!([]);
        let error = serde_json::from_value::<FinishedMessage>(changed).expect_err("no such link");
        assert!(error.to_string().contains("Check the template."), "{error}");
    }
}
