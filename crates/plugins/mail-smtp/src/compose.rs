// SPDX-License-Identifier: Apache-2.0
//! A message as a mail server takes it: its headers and its text, and its HTML beside the text when it has one.

use std::time::SystemTime;

use ever_pinler_core::contract::CallError;
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_mail_api::failure::codes;
use ever_pinler_mail_api::{Address, Message, MessageId};
use lettre::message::header::{HeaderName, HeaderValue};
use lettre::message::{Mailbox, MultiPart, SinglePart};
use time::OffsetDateTime;

/// The address as the mail library takes it. The error never repeats the address.
pub(crate) fn address(address: &Address) -> Result<lettre::Address, CallError> {
    address.as_str().parse().map_err(|_| {
        let log = "a recipient has an address the mail server cannot take";
        CallError::permanent(codes::BAD_MESSAGE, log)
    })
}

/// The bytes of the message, dated `now`. Everybody it is for is in its `To` line.
pub(crate) fn compose(
    from: &Mailbox,
    message: &Message,
    id: &MessageId,
    now: OffsetDateTime,
) -> Result<Vec<u8>, CallError> {
    let mut builder = lettre::Message::builder()
        .from(from.clone())
        .subject(message.subject.clone())
        .message_id(Some(id.as_str().to_owned()))
        .date(SystemTime::from(now));
    for to in &message.to {
        builder = builder.to(Mailbox::new(None, address(to)?));
    }
    for header in &message.headers {
        let name = HeaderName::new_from_ascii(header.name.clone()).map_err(|_| bad_header())?;
        builder = builder.raw_header(HeaderValue::new(name, header.value.clone()));
    }
    let text = message.text.clone();
    let built = match &message.html {
        Some(html) => builder.multipart(MultiPart::alternative_plain_html(text, html.clone())),
        None => builder.singlepart(SinglePart::plain(text)),
    };
    let built = built.map_err(|_| {
        CallError::permanent(codes::BAD_MESSAGE, "the message could not be written")
    })?;
    Ok(built.formatted())
}

fn bad_header() -> CallError {
    CallError::permanent(
        codes::BAD_MESSAGE,
        "a header name the mail server cannot take",
    )
}

/// The id of a message that came without one: a new id at the domain of its `From`, as the old library made it.
pub(crate) fn made_id(from: &Mailbox) -> Result<MessageId, CallError> {
    let left = SystemIds.next().to_string();
    MessageId::new(&left, from.email.domain()).map_err(|_| {
        CallError::permanent(
            codes::BAD_MESSAGE,
            "the domain of the sender cannot carry the id of a message",
        )
    })
}

#[cfg(test)]
mod tests {
    use ever_pinler_mail_api::{Header, Rendered};
    use time::macros::datetime;

    use super::*;

    fn message(html: Option<&str>) -> Message {
        let to = ["marie@example.com", "ops@example.com"]
            .map(|to| Address::parse(to).expect("an address"));
        let rendered = Rendered {
            subject: "Réservation confirmée".to_owned(),
            text: "Ça marche.\n".to_owned(),
            html: html.map(str::to_owned),
        };
        Message::new(to.to_vec(), rendered).header(Header::auto_generated())
    }

    fn written(message: &Message) -> String {
        let from: Mailbox = "Pinler <mail@example.com>".parse().expect("a mailbox");
        let id = MessageId::new("0195-made-up", "example.com").expect("an id");
        let bytes = compose(&from, message, &id, datetime!(2026-08-02 12:00 UTC)).expect("written");
        String::from_utf8(bytes).expect("text")
    }

    #[test]
    fn the_headers_carry_everybody_and_stay_ascii() {
        let text = written(&message(None));
        assert!(text.is_ascii(), "{text}");
        assert!(
            text.contains("To: marie@example.com, ops@example.com\r\n"),
            "{text}"
        );
        assert!(
            text.contains("Message-ID: <0195-made-up@example.com>\r\n"),
            "{text}"
        );
        assert!(
            text.contains("Date: Sun, 02 Aug 2026 12:00:00 +0000\r\n"),
            "{text}"
        );
        assert!(
            text.contains("Auto-Submitted: auto-generated\r\n"),
            "{text}"
        );
        assert!(text.contains("Subject: =?utf-8?"), "{text}");
        assert!(
            text.contains("Content-Type: text/plain; charset=utf-8"),
            "{text}"
        );
    }

    #[test]
    fn html_goes_beside_the_text() {
        let text = written(&message(Some("<p>Ça marche.</p>")));
        assert!(
            text.contains("Content-Type: multipart/alternative;"),
            "{text}"
        );
        assert!(
            text.contains("Content-Type: text/html; charset=utf-8"),
            "{text}"
        );
    }

    #[test]
    fn a_made_id_is_new_each_time_at_the_senders_domain() {
        let from: Mailbox = "mail@example.com".parse().expect("a mailbox");
        let (first, second) = (
            made_id(&from).expect("an id"),
            made_id(&from).expect("an id"),
        );
        assert_ne!(first, second);
        assert!(first.as_str().ends_with("@example.com>"), "{first:?}");
    }
}
