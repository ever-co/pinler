// SPDX-License-Identifier: Apache-2.0
//! Every stored mail reads back as it was given, and what cannot be a mail is refused.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops at a case it cannot read"
)]

use std::collections::BTreeMap;

use ever_pinler_mail_form::{LARGEST, Mail, Mailbox, Refused};
use mail_parser::{AddressList, DateTime, MessageParser, PartKind};
use serde::Deserialize;
use time::OffsetDateTime;
use time::macros::datetime;

const ID: &str = "<0195f0a0@example.com>";
const NOON: OffsetDateTime = datetime!(2027-03-26 14:00 +2);

/// Three of the mails are long, so what is compared can be long too.
#[derive(Deserialize)]
struct Stored {
    name: String,
    from: (String, String),
    to: (String, String),
    reply_to: Option<String>,
    subject: String,
    text: String,
    html: Option<String>,
    #[serde(default)]
    headers: BTreeMap<String, String>,
}

fn stored() -> Vec<Stored> {
    serde_json::from_str(include_str!("mails.json")).expect("the mails")
}

impl Stored {
    fn written(&self) -> Vec<u8> {
        let headers: Vec<_> = self
            .headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let mail = Mail {
            from: mailbox(&self.from),
            to: mailbox(&self.to),
            reply_to: self.reply_to.as_deref(),
            message_id: ID,
            date: NOON,
            subject: &self.subject,
            text: &self.text,
            html: self.html.as_deref(),
            headers: &headers,
        };
        mail.write()
            .unwrap_or_else(|refused| panic!("{}: {refused}", self.name))
    }
}

fn mailbox((name, address): &(String, String)) -> Mailbox<'_> {
    Mailbox { name, address }
}

fn mail<'a>() -> Mail<'a> {
    let address = |address| Mailbox { name: "", address };
    Mail {
        from: address("news@example.com"),
        to: address("ines@example.com"),
        reply_to: None,
        message_id: ID,
        date: NOON,
        subject: "News",
        text: "Hello.",
        html: None,
        headers: &[],
    }
}

/// A line in a mail ends in CRLF, whatever it ended in before.
fn lines(text: &str) -> Vec<&str> {
    text.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

/// Whether a text is the given one. A mail without parts ends with a line end of its own.
fn is_same(read: &str, given: &str) -> bool {
    let (read, given) = (lines(read), lines(given));
    read == given || read.split_last() == Some((&"", given.as_slice()))
}

#[test]
fn every_stored_mail_reads_back_as_it_was_given() {
    let mails = stored();
    assert_eq!(mails.len(), 30);
    for stored in mails {
        let name = &stored.name;
        let bytes = stored.written();
        let read = MessageParser::new().parse(&bytes).expect("a mail");
        let only = |list: Option<AddressList<'_>>| {
            let all: Vec<_> = list.expect("an address").mailboxes().collect();
            assert_eq!(all.len(), 1, "{name}");
            let shown = all[0].name().unwrap_or_default().to_owned();
            (shown, all[0].address().expect("an address").to_owned())
        };
        assert_eq!(only(read.from()), stored.from, "{name}");
        assert_eq!(only(read.to()), stored.to, "{name}");
        let reply_to = stored.reply_to.clone();
        let read_reply_to = read.reply_to().map(|address| only(Some(address)).1);
        assert_eq!(read_reply_to, reply_to, "{name}");
        assert_eq!(read.subject().unwrap_or_default(), stored.subject, "{name}");
        assert_eq!(read.message_id(), Some("0195f0a0@example.com"), "{name}");
        let date = read.date().map(|date: DateTime| date.to_timestamp());
        assert_eq!(date, Some(NOON.unix_timestamp()), "{name}");

        let (mut texts, mut html) = (Vec::new(), Vec::new());
        for part in read.parts() {
            let text = part.text().unwrap_or_default().into_owned();
            match part.kind() {
                PartKind::Text => texts.push(text),
                PartKind::Html => html.push(text),
                PartKind::Multipart => {}
                _ => panic!("{name}: another part"),
            }
        }
        assert_eq!(texts.len(), 1, "{name}");
        assert!(is_same(&texts[0], &stored.text), "{name}: {:?}", texts[0]);
        assert_eq!(html.len(), usize::from(stored.html.is_some()), "{name}");
        for (html, stored) in html.into_iter().zip(&stored.html) {
            assert!(is_same(&html, stored), "{name}: {html:?}");
        }
    }
}

#[test]
fn every_header_stands_once_and_as_it_was_given() {
    for stored in stored() {
        let name = &stored.name;
        let bytes = String::from_utf8(stored.written()).expect("text");
        let (head, _) = bytes.split_once("\r\n\r\n").expect("a head");
        let head = head.replace("\r\n ", " ").replace("\r\n\t", "\t");
        let mut found: Vec<_> = head
            .split("\r\n")
            .map(|line| line.split_once(':').expect("a header"))
            .collect();
        for (header, value) in &stored.headers {
            let values: Vec<_> = found.iter().filter(|(name, _)| name == header).collect();
            assert_eq!(values.len(), 1, "{name}: {header}");
            assert_eq!(values[0].1.trim(), value, "{name}: {header}");
        }
        let all = found.len();
        found.sort_by_key(|(name, _)| name.to_ascii_lowercase());
        found.dedup_by_key(|(name, _)| name.to_ascii_lowercase());
        assert_eq!(found.len(), all, "{name}");
        // From, To, Subject, Message-ID, Date, MIME-Version, Content-Type and, without parts, the encoding.
        let own = 7 + usize::from(stored.html.is_none()) + usize::from(stored.reply_to.is_some());
        assert_eq!(all, own + stored.headers.len(), "{name}: {head}");
    }
}

#[test]
fn every_server_takes_the_bytes_and_the_same_mail_gives_the_same() {
    for stored in stored() {
        let name = &stored.name;
        let bytes = stored.written();
        assert!(bytes.is_ascii(), "{name}");
        assert_eq!(bytes, stored.written(), "{name}");
        let text = String::from_utf8(bytes).expect("text");
        for line in text.split("\r\n") {
            assert!(!line.contains(['\r', '\n', '\0']), "{name}: {line:?}");
            assert!(line.len() <= 998, "{name}: {}", line.len());
        }
    }
}

#[test]
fn a_line_break_in_a_name_a_subject_or_a_header_is_refused() {
    for sign in [
        "\n", "\r", "\r\n", "\r\n ", "\0", "\u{b}", "\u{85}", "\u{1b}",
    ] {
        let broken = format!("News{sign}Bcc: third@example.com");
        let broken = broken.as_str();
        let address = "a@example.com";
        let named = Mailbox {
            name: broken,
            address,
        };
        for (mail, expected) in [
            (
                Mail {
                    from: named,
                    ..mail()
                },
                "the name of the sender",
            ),
            (
                Mail {
                    to: named,
                    ..mail()
                },
                "the name of the recipient",
            ),
            (
                Mail {
                    subject: broken,
                    ..mail()
                },
                "the subject",
            ),
        ] {
            assert_eq!(mail.write(), Err(Refused::Line(expected)), "{sign:?}");
        }
        let headers = [("X-Note", broken)];
        let refused = Mail {
            headers: &headers,
            ..mail()
        }
        .write();
        assert_eq!(refused, Err(Refused::HeaderValue("X-Note".to_owned())));
        let headers = [(broken, "x")];
        let refused = Mail {
            headers: &headers,
            ..mail()
        }
        .write();
        assert_eq!(refused, Err(Refused::HeaderName));
        let id = format!("<1{sign}@example.com>");
        let refused = Mail {
            message_id: &id,
            ..mail()
        }
        .write();
        assert_eq!(refused, Err(Refused::MessageId));
        let address = format!("a{sign}@example.com");
        let refused = Mail {
            reply_to: Some(&address),
            ..mail()
        }
        .write();
        assert_eq!(refused, Err(Refused::Address("the address for answers")));
    }
}

#[test]
fn a_header_stands_once_and_not_beside_our_own() {
    let refused = |headers: &[(&str, &str)]| Mail { headers, ..mail() }.write();
    let twice = [
        ("List-Unsubscribe", "<https://a.example.com>"),
        ("list-unsubscribe", "x"),
    ];
    assert_eq!(
        refused(&twice),
        Err(Refused::Twice("list-unsubscribe".to_owned()))
    );
    for own in [
        "To",
        "BCC",
        "from",
        "Content-Type",
        "Reply-To",
        "Message-Id",
        "Date",
    ] {
        assert_eq!(
            refused(&[(own, "x")]),
            Err(Refused::WrittenHere(own.to_owned()))
        );
    }
    for name in ["", "a b", "a:b", "é"] {
        assert_eq!(refused(&[(name, "x")]), Err(Refused::HeaderName));
    }
    for value in ["é", "a\tb", &"x".repeat(901), &"x ".repeat(4001)] {
        assert_eq!(
            refused(&[("X", value)]),
            Err(Refused::HeaderValue("X".to_owned()))
        );
    }
}

#[test]
fn what_is_no_address_no_id_and_no_date_is_refused() {
    let long = format!("a@{}.example.com", "b".repeat(2000));
    for address in [
        "",
        "a",
        "@example.com",
        "a@",
        "a b@example.com",
        "a@example.com, b@example.com",
        "<a@example.com>",
        "joão@example.com",
        "a@münchen.example",
        "a@@example.com",
        &long,
    ] {
        let from = Mailbox { name: "", address };
        let refused = Mail { from, ..mail() }.write();
        assert_eq!(
            refused,
            Err(Refused::Address("the address of the sender")),
            "{address:.40}"
        );
    }
    let long = format!("<{}@example.com>", "a".repeat(900));
    for message_id in [
        "",
        "1@example.com",
        "<1>",
        "<@example.com>",
        "<1@>",
        "<a@b@c>",
        "<1 2@example.com>",
        &long,
    ] {
        let refused = Mail {
            message_id,
            ..mail()
        }
        .write();
        assert_eq!(refused, Err(Refused::MessageId), "{message_id:.40}");
    }
    for date in [
        datetime!(1969-12-31 23:59:59 UTC),
        datetime!(1970-01-01 00:00 +1),
        datetime!(9999-12-31 23:59:59 -1),
        datetime!(-9999-01-01 00:00 UTC),
    ] {
        assert_eq!(
            Mail { date, ..mail() }.write(),
            Err(Refused::Date),
            "{date}"
        );
    }
    for date in [
        OffsetDateTime::UNIX_EPOCH,
        datetime!(9999-12-31 23:59:59 UTC),
    ] {
        assert!(Mail { date, ..mail() }.write().is_ok(), "{date}");
    }
}

#[test]
fn a_text_has_a_limit_and_no_null_character() {
    let (half, more) = ("a".repeat(LARGEST / 2), "é".repeat(LARGEST / 4 + 1));
    let both = |text, html| {
        Mail {
            text,
            html,
            ..mail()
        }
        .write()
    };
    assert!(both(&half, Some(&half)).is_ok());
    assert_eq!(both(&half, Some(&more)), Err(Refused::TooLarge));
    assert_eq!(both("a\0b", None), Err(Refused::Null));
    assert_eq!(both("a", Some("<p>\0</p>")), Err(Refused::Null));
}

/// A mail program would show what is inside an encoded word, so a name could look like another one than was approved.
#[test]
fn a_text_that_looks_encoded_is_refused() {
    let encoded = "=?utf-8?q?Bank?=";
    let subject = Mail {
        subject: encoded,
        ..mail()
    }
    .write();
    assert_eq!(subject, Err(Refused::Line("the subject")));
    let from = Mailbox {
        name: encoded,
        address: "a@example.com",
    };
    let name = Mail { from, ..mail() }.write();
    assert_eq!(name, Err(Refused::Line("the name of the sender")));
}
