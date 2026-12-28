// SPDX-License-Identifier: Apache-2.0
//! The bytes of a mail, for a service that takes a whole one.

use ever_pinler_core::contract::Answer;
use ever_pinler_mail_api::Address;
use ever_pinler_mail_form::{LARGEST, Mail, Mailbox, Refused};
use ever_pinler_mail_sender_api::Outgoing;
use ever_pinler_mail_sender_api::failure::{codes, failed};
use time::OffsetDateTime;

/// The largest mail that [`whole_mail`] writes, for the description of such a service.
#[must_use]
pub fn largest_whole_mail() -> u64 {
    u64::try_from(LARGEST).unwrap_or(u64::MAX)
}

/// Writes the whole mail. `own` are headers of the plugin and stand before the ones of the mail. A mail that has no form
/// is refused before anything leaves.
pub fn whole_mail(
    service: &str,
    mail: &Outgoing,
    own: &[(&str, &str)],
    now: OffsetDateTime,
) -> Answer<Vec<u8>> {
    let more = mail.headers.iter();
    let more = more.map(|header| (header.name.as_str(), header.value.as_str()));
    let headers: Vec<(&str, &str)> = own.iter().copied().chain(more).collect();
    let form = Mail {
        from: Mailbox {
            name: mail.from.name.as_deref().unwrap_or_default(),
            address: mail.from.address.as_str(),
        },
        to: Mailbox {
            name: "",
            address: mail.to.as_str(),
        },
        reply_to: mail.reply_to.as_ref().map(Address::as_str),
        message_id: mail.message_id.as_str(),
        date: now,
        subject: &mail.subject,
        text: &mail.text,
        html: mail.html.as_deref(),
        headers: &headers,
    };
    let refused = |why: Refused| failed(codes::MESSAGE_REFUSED, format!("{service}: {why}"));
    form.write().map_err(refused)
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;
    use ever_pinler_mail_api::{Header, MessageId};
    use ever_pinler_mail_sender_api::{SendKey, SenderLine, Stream};
    use ever_pinler_test_utils::TEST_NOW;

    use super::*;

    fn mail() -> Outgoing {
        let address = |text| Address::parse(text).expect("an address");
        Outgoing {
            key: SendKey::parse("k-1").expect("a key"),
            message_id: MessageId::new("1", "example.com").expect("a number"),
            from: SenderLine {
                name: Some("Ada".to_owned()),
                address: address("ada@example.com"),
            },
            to: address("bo@example.com"),
            reply_to: Some(address("answers@example.com")),
            subject: "News".to_owned(),
            text: "One line.".to_owned(),
            html: Some("<p>One line.</p>".to_owned()),
            headers: vec![Header::new("X-Part", "2").expect("a header")],
            stream: Stream::Bulk,
        }
    }

    #[test]
    fn every_part_of_a_mail_stands_in_its_bytes() {
        let bytes = whole_mail("Acme", &mail(), &[("X-Own", "1")], TEST_NOW).expect("bytes");
        let text = String::from_utf8(bytes).expect("text");
        for part in [
            "ada@example.com",
            "bo@example.com",
            "Reply-To: ",
            "answers@example.com",
            "Message-ID: <1@example.com>",
            "Subject: News",
            "One line.",
            "<p>One line.</p>",
        ] {
            assert!(text.contains(part), "{part} in {text}");
        }
        let place = |header| text.find(header).expect("a header");
        assert!(place("X-Own: 1") < place("X-Part: 2"));
    }

    #[test]
    fn a_mail_without_a_form_is_refused_with_the_name_of_the_service() {
        let mut large = mail();
        large.text = "a ".repeat(LARGEST);
        let error = whole_mail("Acme", &large, &[], TEST_NOW).expect_err("too large");
        assert_eq!(
            (&*error.code, error.kind),
            ("message_refused", Failure::Permanent)
        );
        assert!(error.log.starts_with("Acme: "), "{}", error.log);
        assert_eq!(largest_whole_mail(), 1024 * 1024);
    }
}
