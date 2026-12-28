// SPDX-License-Identifier: Apache-2.0
//! One mail to one person, and what the service answers.

use ever_pinler_core::contract::Answer;
use ever_pinler_mail_api::{Address, Header, MessageId};
use ever_pinler_mailbox_api::opaque_text;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::describe::{SenderDescription, Stream};
use crate::failure::{codes, failed};

/// The key of a mail: the same mail has the same key. 1 to 64 letters, digits, `-` and `_`, because every service takes
/// those.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(extend("pattern" = "^[A-Za-z0-9_-]{1,64}$"))]
pub struct SendKey(String);

/// A text that is no key of a mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoSendKey;

impl std::fmt::Display for NoSendKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("must be 1 to 64 letters, digits, - and _")
    }
}

impl std::error::Error for NoSendKey {}

impl SendKey {
    /// Reads a key.
    pub fn parse(text: impl Into<String>) -> Result<Self, NoSendKey> {
        let text = text.into();
        let is_allowed = |byte: u8| byte.is_ascii_alphanumeric() || b"-_".contains(&byte);
        if (1..=64).contains(&text.len()) && text.bytes().all(is_allowed) {
            return Ok(Self(text));
        }
        Err(NoSendKey)
    }

    /// The key.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SendKey {
    type Error = NoSendKey;

    fn try_from(text: String) -> Result<Self, NoSendKey> {
        Self::parse(text)
    }
}

impl From<SendKey> for String {
    fn from(key: SendKey) -> Self {
        key.0
    }
}

opaque_text!(
    /// A mail at the service. A service that gives none answers the number of the mail, its `Message-ID`.
    ServiceId
);

/// Who a mail comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SenderLine {
    /// The name beside the address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The address.
    pub address: Address,
}

/// One mail to one person. It has room for one recipient, so nobody ever sees whom else a mail went to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Outgoing {
    /// Its key. It travels with the mail, so that a report can name it.
    pub key: SendKey,
    /// Its number, the `Message-ID` we want it to have.
    pub message_id: MessageId,
    /// Who it comes from.
    pub from: SenderLine,
    /// Who gets it.
    pub to: Address,
    /// Where an answer goes, when that is another address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<Address>,
    /// The subject, one line.
    pub subject: String,
    /// The text every mail program shows.
    pub text: String,
    /// The same as HTML.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    /// More headers, such as the two of the way out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<Header>,
    /// The way it takes at the service.
    pub stream: Stream,
}

impl Outgoing {
    /// Refuses a mail that this service cannot send, before anything leaves. No error names an address.
    ///
    /// Every plugin calls it first.
    pub fn check(&self, can: &SenderDescription) -> Answer<()> {
        let refuse = |why: &str| Err(failed(codes::MESSAGE_REFUSED, why.to_owned()));
        let is_line = |text: &str| !text.chars().any(char::is_control);
        if !is_line(self.from.name.as_deref().unwrap_or_default()) {
            return refuse("the name of a sender is one line");
        }
        if !is_line(&self.subject) {
            return refuse("the subject of a mail is one line");
        }
        if self.text.contains('\0') || self.html.as_deref().unwrap_or_default().contains('\0') {
            return refuse("a mail holds no null character");
        }
        for header in &self.headers {
            if header.name.eq_ignore_ascii_case("reply-to") {
                return refuse("the address for answers has a field of its own");
            }
            let checked = Header::new(header.name.clone(), header.value.clone());
            if let Err(error) = checked {
                return refuse(&error.to_string());
            }
        }
        if self.bytes() > can.largest_mail {
            return refuse("the mail is larger than the service takes");
        }
        if !can.streams.contains(&self.stream) {
            return refuse("the service has no such stream");
        }
        Ok(())
    }

    /// About how large the mail is, in bytes, before the service packs it.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        let html = self.html.as_deref().unwrap_or_default();
        let headers = self
            .headers
            .iter()
            .map(|one| one.name.len() + one.value.len());
        let bytes = self.subject.len() + self.text.len() + html.len() + headers.sum::<usize>();
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }
}

/// A mail the service took.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SentMail {
    /// Its id at the service.
    pub service_id: ServiceId,
    /// The number that went out: ours, or the one the service put in its place. An answer of the person names it.
    pub message_id: MessageId,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::describe::tests::able;

    fn mail() -> Outgoing {
        let address = |text| Address::parse(text).expect("an address");
        Outgoing {
            key: SendKey::parse("k-1").expect("a key"),
            message_id: MessageId::new("1", "example.com").expect("a number"),
            from: SenderLine {
                name: Some("Ada".to_owned()),
                address: address("news@example.com"),
            },
            to: address("bo@example.com"),
            reply_to: None,
            subject: "Hello".to_owned(),
            text: "One line.".to_owned(),
            html: None,
            headers: Vec::new(),
            stream: Stream::Bulk,
        }
    }

    fn refusal(mail: &Outgoing, can: &SenderDescription) -> String {
        let error = mail.check(can).expect_err("a refusal");
        assert_eq!(error.code, "message_refused");
        error.log
    }

    #[test]
    fn a_mail_with_two_recipients_cannot_be_written_down() {
        let mut written = serde_json::to_value(mail()).expect("JSON");
        assert!(serde_json::from_value::<Outgoing>(written.clone()).is_ok());
        let two: [Value; 2] = [
            json!(["bo@example.com", "cy@example.com"]),
            json!("bo@example.com, cy@example.com"),
        ];
        for recipients in two {
            written["to"] = recipients;
            assert!(serde_json::from_value::<Outgoing>(written.clone()).is_err());
        }
    }

    #[test]
    fn a_mail_the_service_cannot_send_is_refused_before_it_leaves() {
        let can = able();
        assert_eq!(mail().check(&can), Ok(()));
        let mut two_lines = mail();
        two_lines.subject = "Hello\r\nBcc: cy@example.com".to_owned();
        assert!(refusal(&two_lines, &can).contains("one line"));
        let mut name = mail();
        name.from.name = Some("Ada\n".to_owned());
        assert!(refusal(&name, &can).contains("one line"));
        let mut header = mail();
        header.headers = vec![Header {
            name: "Bcc".to_owned(),
            value: "x".to_owned(),
        }];
        assert!(refusal(&header, &can).contains("Bcc"));
        header.headers[0].name = "X-SMTPAPI".to_owned();
        assert!(refusal(&header, &can).contains("an order"));
        header.headers[0].name = "reply-to".to_owned();
        assert!(refusal(&header, &can).contains("a field of its own"));
        let mut zero = mail();
        zero.html = Some("a\0".to_owned());
        assert!(refusal(&zero, &can).contains("null"));
    }

    #[test]
    fn the_size_holds_at_its_edge() {
        let mail = mail();
        let edge = SenderDescription {
            largest_mail: mail.bytes(),
            ..able()
        };
        assert_eq!(mail.check(&edge), Ok(()));
        let under = SenderDescription {
            largest_mail: mail.bytes() - 1,
            ..able()
        };
        assert!(refusal(&mail, &under).contains("larger"));
        let other = SenderDescription {
            streams: vec![Stream::Service],
            ..able()
        };
        assert!(refusal(&mail, &other).contains("stream"));
    }

    #[test]
    fn a_key_fits_every_service() {
        assert!(SendKey::parse("aZ0-_").is_ok());
        assert!(SendKey::parse("a".repeat(64)).is_ok());
        for wrong in ["", "a b", "a@b", "ä"] {
            assert_eq!(SendKey::parse(wrong), Err(NoSendKey));
        }
        assert_eq!(SendKey::parse("a".repeat(65)), Err(NoSendKey));
    }
}
