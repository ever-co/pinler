// SPDX-License-Identifier: Apache-2.0
//! One message, as a module or a plugin hands it to the provider.

use std::borrow::Cow;

use ever_pinler_core::contract::CallError;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::address::Address;
use crate::failure::codes;
use crate::template::Rendered;

/// Which of the installation's senders a message goes out with: its server, its login and its `From`. The operator sets
/// each one up; a message names it and never the server itself.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SenderName(Cow<'static, str>);

/// Why a text is not the name of a sender.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("a sender is named by a lower-case word of up to 64 letters, digits and hyphens")]
pub struct SenderNameError;

impl SenderName {
    /// The mail of the installation itself, such as signing in. The one a message without a sender uses.
    pub const INSTALLATION: Self = Self(Cow::Borrowed("installation"));
    /// The mail of alerts, which falls back to the installation's when the operator gave it nothing of its own.
    pub const ALERTS: Self = Self(Cow::Borrowed("alerts"));

    /// Reads the name of a sender.
    pub fn parse(text: impl Into<String>) -> Result<Self, SenderNameError> {
        let text = text.into();
        let mut characters = text.chars();
        let starts_with_letter = characters
            .next()
            .is_some_and(|first| first.is_ascii_lowercase());
        let is_word = |character: char| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        };
        if starts_with_letter && text.len() <= 64 && characters.all(is_word) {
            return Ok(Self(Cow::Owned(text)));
        }
        Err(SenderNameError)
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for SenderName {
    fn default() -> Self {
        Self::INSTALLATION
    }
}

impl std::fmt::Display for SenderName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<String> for SenderName {
    type Error = SenderNameError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(text)
    }
}

impl From<SenderName> for String {
    fn from(name: SenderName) -> Self {
        name.0.into_owned()
    }
}

impl JsonSchema for SenderName {
    fn schema_name() -> Cow<'static, str> {
        "SenderName".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "string", "pattern": "^[a-z][a-z0-9-]{0,63}$" })
    }
}

/// The id of a message, `<left@right>`. A message sent again with the same id is one message to mail programs, so a
/// caller that may send twice gives a stable one.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct MessageId(String);

/// Why a text is not the id of a message.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the id of a message is written <left@right>, without spaces or other angle brackets")]
pub struct MessageIdError;

impl MessageId {
    /// The id `<left@right>`.
    pub fn new(left: &str, right: &str) -> Result<Self, MessageIdError> {
        Self::parse(&format!("<{left}@{right}>"))
    }

    /// Reads an id with its angle brackets.
    pub fn parse(text: &str) -> Result<Self, MessageIdError> {
        let inside = text
            .strip_prefix('<')
            .and_then(|rest| rest.strip_suffix('>'));
        let (left, right) = inside
            .and_then(|inside| inside.split_once('@'))
            .ok_or(MessageIdError)?;
        if is_id_part(left) && is_id_part(right) {
            return Ok(Self(text.to_owned()));
        }
        Err(MessageIdError)
    }

    /// The id with its angle brackets.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_id_part(part: &str) -> bool {
    let is_allowed = |character: char| character.is_ascii_graphic() && !"<>@".contains(character);
    !part.is_empty() && part.chars().all(is_allowed)
}

impl TryFrom<String> for MessageId {
    type Error = MessageIdError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text)
    }
}

impl From<MessageId> for String {
    fn from(id: MessageId) -> Self {
        id.0
    }
}

impl JsonSchema for MessageId {
    fn schema_name() -> Cow<'static, str> {
        "MessageId".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "string", "pattern": "^<[!-;=?-~]+@[!-;=?-~]+>$" })
    }
}

/// A header beside the ones the provider writes, such as `Auto-Submitted`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "RawHeader")]
pub struct Header {
    /// Its name, as it is written.
    pub name: String,
    /// Its value: printable ASCII on one line.
    pub value: String,
}

/// A header as it arrives, before it is checked.
#[derive(Deserialize, JsonSchema)]
struct RawHeader {
    /// Its name.
    name: String,
    /// Its value.
    value: String,
}

/// Why a header cannot travel beside the others.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HeaderError {
    /// The name is not a header name.
    #[error("a header name is printable ASCII without a colon or a space")]
    Name,
    /// The provider writes this header itself.
    #[error("the provider writes the header {0} itself")]
    Reserved(String),
    /// A mail service would take this header as an order.
    #[error("a mail service would take the header {0} as an order")]
    Order(String),
    /// The value is not one line of printable ASCII.
    #[error("the value of the header {0} is not one line of printable ASCII")]
    Value(String),
}

/// The headers that the provider writes from the message itself, or that a mail server adds.
const RESERVED: [&str; 13] = [
    "bcc",
    "cc",
    "content-transfer-encoding",
    "content-type",
    "date",
    "from",
    "message-id",
    "mime-version",
    "received",
    "return-path",
    "sender",
    "subject",
    "to",
];

/// The beginnings of the headers by which a mail gives orders to the service it goes through: count its opens, take
/// another way, sign for somebody else, or go to more people. Every service leaves them in the hands of whoever writes the
/// mail, so no text of a person may become one.
const ORDERS: [&str; 11] = [
    "resend-",
    "resent-",
    "x-mailgun-",
    "x-mailin-",
    "x-mc-",
    "x-mj-",
    "x-msys-",
    "x-pm-",
    "x-ses-",
    "x-sib-",
    "x-smtpapi",
];

impl Header {
    /// A header with its value.
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Result<Self, HeaderError> {
        let (name, value) = (name.into(), value.into());
        let is_name = |character: char| character.is_ascii_graphic() && character != ':';
        if name.is_empty() || !name.chars().all(is_name) {
            return Err(HeaderError::Name);
        }
        let small = name.to_ascii_lowercase();
        if RESERVED.contains(&small.as_str()) {
            return Err(HeaderError::Reserved(name));
        }
        if ORDERS.iter().any(|begin| small.starts_with(begin)) {
            return Err(HeaderError::Order(name));
        }
        let is_value =
            |character: char| character.is_ascii_graphic() || character == ' ' || character == '\t';
        if !value.chars().all(is_value) {
            return Err(HeaderError::Value(name));
        }
        Ok(Self { name, value })
    }

    /// `Auto-Submitted: auto-generated`: a program wrote this message, so nobody should answer it automatically.
    #[must_use]
    pub fn auto_generated() -> Self {
        Self {
            name: "Auto-Submitted".to_owned(),
            value: "auto-generated".to_owned(),
        }
    }
}

impl TryFrom<RawHeader> for Header {
    type Error = HeaderError;

    fn try_from(raw: RawHeader) -> Result<Self, Self::Error> {
        Self::new(raw.name, raw.value)
    }
}

/// One message to one or more people, who all see each other in its `To` line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Message {
    /// The sender it goes out with.
    #[serde(default)]
    pub sender: SenderName,
    /// Who gets it, at least one.
    pub to: Vec<Address>,
    /// The subject, one line.
    pub subject: String,
    /// The text every mail program shows.
    pub text: String,
    /// The same as HTML, for the programs that show it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    /// A stable id. Without one the provider makes one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<MessageId>,
    /// More headers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<Header>,
}

impl Message {
    /// A rendered template for these people, with the installation's sender.
    #[must_use]
    pub fn new(to: Vec<Address>, rendered: Rendered) -> Self {
        Self {
            sender: SenderName::default(),
            to,
            subject: rendered.subject,
            text: rendered.text,
            html: rendered.html,
            message_id: None,
            headers: Vec::new(),
        }
    }

    /// The same message with another sender.
    #[must_use]
    pub fn sender(mut self, sender: SenderName) -> Self {
        self.sender = sender;
        self
    }

    /// The same message with a stable id.
    #[must_use]
    pub fn message_id(mut self, id: MessageId) -> Self {
        self.message_id = Some(id);
        self
    }

    /// The same message with one more header.
    #[must_use]
    pub fn header(mut self, header: Header) -> Self {
        self.headers.push(header);
        self
    }

    /// Refuses a message no mail server should see, before anything is sent. The error never names an address.
    pub fn check(&self) -> Result<(), CallError> {
        let refuse = |why: &str| Err(CallError::permanent(codes::BAD_MESSAGE, why.to_owned()));
        if self.to.is_empty() {
            return refuse("a message needs at least one recipient");
        }
        if self.subject.contains(['\r', '\n']) {
            return refuse("the subject of a message is one line");
        }
        let has_null = |text: &str| text.contains('\0');
        let html = self.html.as_deref().unwrap_or_default();
        if has_null(&self.subject) || has_null(&self.text) || has_null(html) {
            return refuse("a message holds no null character");
        }
        for header in &self.headers {
            let checked = Header::new(header.name.clone(), header.value.clone());
            if let Err(error) = checked {
                return refuse(&error.to_string());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(text: &str) -> Address {
        Address::parse(text).expect("an address")
    }

    fn message() -> Message {
        let rendered = Rendered {
            subject: "Sign in to Pinler".to_owned(),
            text: "Open this single-use link to sign in.".to_owned(),
            html: None,
        };
        Message::new(vec![address("marie@example.com")], rendered)
    }

    #[test]
    fn a_sender_is_a_short_lower_case_word() {
        assert_eq!(SenderName::default(), SenderName::INSTALLATION);
        assert_eq!(SenderName::parse("alerts"), Ok(SenderName::ALERTS));
        for bad in ["", "Alerts", "1st", "alerts sender", &"a".repeat(65)] {
            assert_eq!(SenderName::parse(bad), Err(SenderNameError), "{bad:?}");
        }
    }

    #[test]
    fn a_message_id_has_its_angle_brackets() {
        let id = MessageId::new("0195-made-up", "research-alerts.pinler").expect("an id");
        assert_eq!(id.as_str(), "<0195-made-up@research-alerts.pinler>");
        for bad in [
            "0195@x",
            "<0195>",
            "<0195@x\r\nBcc: a@example.com>",
            "<a b@x>",
            "<@x>",
            "<a@>",
        ] {
            assert_eq!(MessageId::parse(bad), Err(MessageIdError), "{bad:?}");
        }
    }

    #[test]
    fn a_header_cannot_replace_or_break_the_others() {
        assert_eq!(
            Header::auto_generated(),
            Header::new("Auto-Submitted", "auto-generated").expect("a header")
        );
        assert_eq!(
            Header::new("Bcc", "all@example.com"),
            Err(HeaderError::Reserved("Bcc".to_owned()))
        );
        assert_eq!(
            Header::new("SUBJECT", "Approve now"),
            Err(HeaderError::Reserved("SUBJECT".to_owned()))
        );
        assert_eq!(Header::new("X-A: b", "c"), Err(HeaderError::Name));
        let broken = Header::new("X-Note", "one\r\nBcc: all@example.com");
        assert_eq!(broken, Err(HeaderError::Value("X-Note".to_owned())));
        let read: Result<Header, _> =
            serde_json::from_str(r#"{"name":"To","value":"all@example.com"}"#);
        assert!(read.is_err());
    }

    #[test]
    fn a_header_gives_no_orders_to_a_mail_service() {
        for order in [
            "X-PM-TrackOpens",
            "x-ses-configuration-set",
            "X-Mailgun-Track",
            "X-SMTPAPI",
            "Resent-Bcc",
        ] {
            let refused = Header::new(order, "yes");
            assert_eq!(refused, Err(HeaderError::Order(order.to_owned())));
        }
        for fine in ["List-Unsubscribe", "Auto-Submitted", "Feedback-ID", "X-PMX"] {
            assert!(Header::new(fine, "yes").is_ok(), "{fine}");
        }
    }

    #[test]
    fn a_message_no_server_should_see_is_refused_without_naming_anybody() {
        assert_eq!(message().check(), Ok(()));
        let mut nobody = message();
        nobody.to.clear();
        let mut two_lines = message();
        two_lines.subject = "Sign in\r\nBcc: all@example.com".to_owned();
        let mut planted = message();
        planted.headers.push(Header {
            name: "From".to_owned(),
            value: "boss@example.com".to_owned(),
        });
        for bad in [nobody, two_lines, planted] {
            let refused = bad.check().expect_err("refused");
            assert_eq!(refused.code, codes::BAD_MESSAGE);
            assert!(!refused.log.contains("example.com"), "{}", refused.log);
        }
    }

    #[test]
    fn a_message_without_a_sender_uses_the_installations() {
        let json = serde_json::json!({ "to": ["marie@example.com"], "subject": "Hello", "text": "Hello." });
        let read: Message = serde_json::from_value(json).expect("a message");
        assert_eq!(read.sender, SenderName::INSTALLATION);
        let alerts = message()
            .sender(SenderName::ALERTS)
            .header(Header::auto_generated());
        let back: Message =
            serde_json::from_value(serde_json::to_value(&alerts).expect("json")).expect("back");
        assert_eq!(back, alerts);
    }
}
