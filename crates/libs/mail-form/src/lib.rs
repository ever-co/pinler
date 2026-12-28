// SPDX-License-Identifier: Apache-2.0
//! Writes one mail into the bytes a mail service takes: from one sender to one person, with its text, its HTML and its
//! headers.
//!
//! The same mail gives the same bytes. They are ASCII, with no line over 998 characters, so every server on the way
//! leaves them as they are.
//!
//! ```
//! use ever_pinler_mail_form::{Mail, Mailbox};
//! use time::macros::datetime;
//!
//! let mail = Mail {
//!     from: Mailbox { name: "Ana from Acme", address: "ana@example.com" },
//!     to: Mailbox { name: "", address: "joao@example.com" },
//!     reply_to: None,
//!     message_id: "<0195@example.com>",
//!     date: datetime!(2027-03-26 09:00 UTC),
//!     subject: "Olá",
//!     text: "Até já.",
//!     html: None,
//!     headers: &[],
//! };
//! let bytes = mail.write().unwrap();
//! assert!(bytes.starts_with(b"From: \"Ana from Acme\" <ana@example.com>\r\nTo: joao@example.com\r\n"));
//! ```

mod refused;

use std::time::{Duration, SystemTime};

use lettre::message::header::{ContentTransferEncoding, ContentType, HeaderName, HeaderValue};
use lettre::message::{MessageBuilder, MultiPart, SinglePart};
use lettre::{Address, Message};
use time::OffsetDateTime;

pub use refused::Refused;

/// Text and HTML of one mail together, in bytes.
pub const LARGEST: usize = 1024 * 1024;
/// A line can have 998 characters, and a word cannot be broken.
const LONGEST_WORD: usize = 900;
/// A name, a subject or the value of a header.
const LONGEST: usize = 8000;
/// The first second a mail program cannot read any more.
const YEAR_10000: u64 = 253_402_300_800;
/// Neither of the two encodings of a body can write these characters, so no text can end its part early.
const BOUNDARY: &str = "=_part";
/// They come from the fields of a mail, or a server on the way adds them.
const WRITTEN_HERE: [&str; 14] = [
    "bcc",
    "cc",
    "content-transfer-encoding",
    "content-type",
    "date",
    "from",
    "message-id",
    "mime-version",
    "received",
    "reply-to",
    "return-path",
    "sender",
    "subject",
    "to",
];

/// One end of a mail.
#[derive(Clone, Copy)]
pub struct Mailbox<'a> {
    /// What a mail program shows. Empty: the address alone.
    pub name: &'a str,
    /// The address, with its domain in ASCII.
    pub address: &'a str,
}

/// A mail to one person.
#[derive(Clone, Copy)]
pub struct Mail<'a> {
    /// Who writes.
    pub from: Mailbox<'a>,
    /// The one person who gets it.
    pub to: Mailbox<'a>,
    /// Where an answer goes, when that is not the sender.
    pub reply_to: Option<&'a str>,
    /// `<left@right>`.
    pub message_id: &'a str,
    /// When it was written.
    pub date: OffsetDateTime,
    /// One line.
    pub subject: &'a str,
    /// The mail as plain text, which every mail has.
    pub text: &'a str,
    /// The same as HTML.
    pub html: Option<&'a str>,
    /// More headers with their values, such as `List-Unsubscribe`. Each name stands once.
    pub headers: &'a [(&'a str, &'a str)],
}

impl Mail<'_> {
    /// The bytes of the mail, or what is wrong with it.
    pub fn write(&self) -> Result<Vec<u8>, Refused> {
        let mut builder = Message::builder()
            .from(
                self.from
                    .checked("the name of the sender", "the address of the sender")?,
            )
            .to(self
                .to
                .checked("the name of the recipient", "the address of the recipient")?)
            .subject(one_line("the subject", self.subject)?)
            .message_id(Some(self.checked_id()?.to_owned()))
            .date(self.checked_date()?);
        if let Some(address) = self.reply_to {
            let address = checked_address("the address for answers", address)?;
            builder = builder.reply_to(address.into());
        }
        self.with_body(self.with_headers(builder)?)
    }

    fn with_headers(&self, mut builder: MessageBuilder) -> Result<MessageBuilder, Refused> {
        for (place, (name, value)) in self.headers.iter().enumerate() {
            let written = HeaderName::new_from_ascii((*name).to_owned());
            let written = written.map_err(|_| Refused::HeaderName)?;
            let is_name = |other: &str| name.eq_ignore_ascii_case(other);
            if WRITTEN_HERE.iter().any(|other| is_name(other)) {
                return Err(Refused::WrittenHere((*name).to_owned()));
            }
            if self.headers[..place]
                .iter()
                .any(|(other, _)| is_name(other))
            {
                return Err(Refused::Twice((*name).to_owned()));
            }
            if !is_printable(value) || !is_short(value) {
                return Err(Refused::HeaderValue((*name).to_owned()));
            }
            builder = builder.raw_header(HeaderValue::new(written, (*value).to_owned()));
        }
        Ok(builder)
    }

    fn with_body(&self, builder: MessageBuilder) -> Result<Vec<u8>, Refused> {
        let html = self.html.unwrap_or_default();
        if self.text.len().saturating_add(html.len()) > LARGEST {
            return Err(Refused::TooLarge);
        }
        if self.text.contains('\0') || html.contains('\0') {
            return Err(Refused::Null);
        }
        let text = part(ContentType::TEXT_PLAIN, self.text);
        let built = match self.html {
            None => builder.singlepart(text),
            Some(html) => {
                let parts = MultiPart::alternative().boundary(BOUNDARY);
                let html = part(ContentType::TEXT_HTML, html);
                builder.multipart(parts.singlepart(text).singlepart(html))
            }
        };
        let built = built.map_err(|error| Refused::Unwritten(error.to_string()))?;
        Ok(built.formatted())
    }

    fn checked_id(&self) -> Result<&str, Refused> {
        let inside = self.message_id.strip_prefix('<');
        let inside = inside.and_then(|id| id.strip_suffix('>'));
        let sides = inside.and_then(|id| id.split_once('@'));
        let is_side = |side: &str| {
            let is_allowed = |sign: char| sign.is_ascii_graphic() && !"<>@".contains(sign);
            !side.is_empty() && side.chars().all(is_allowed)
        };
        let is_id = sides.is_some_and(|(left, right)| is_side(left) && is_side(right));
        if is_id && self.message_id.len() <= LONGEST_WORD {
            Ok(self.message_id)
        } else {
            Err(Refused::MessageId)
        }
    }

    fn checked_date(&self) -> Result<SystemTime, Refused> {
        let seconds = u64::try_from(self.date.unix_timestamp()).ok();
        let seconds = seconds.filter(|seconds| *seconds < YEAR_10000);
        let after = seconds.map(Duration::from_secs).ok_or(Refused::Date)?;
        SystemTime::UNIX_EPOCH
            .checked_add(after)
            .ok_or(Refused::Date)
    }
}

impl Mailbox<'_> {
    fn checked(
        &self,
        name: &'static str,
        address: &'static str,
    ) -> Result<lettre::message::Mailbox, Refused> {
        let name = one_line(name, self.name)?;
        let name = (!name.is_empty()).then_some(name);
        let address = checked_address(address, self.address)?;
        Ok(lettre::message::Mailbox::new(name, address))
    }
}

fn checked_address(what: &'static str, address: &str) -> Result<Address, Refused> {
    let is_plain = address.chars().all(|sign| sign.is_ascii_graphic());
    let read = is_plain.then(|| address.parse().ok()).flatten();
    read.ok_or(Refused::Address(what))
}

/// A text of one line for people. It begins no encoded word, because a mail program would show what is inside instead.
fn one_line(what: &'static str, text: &str) -> Result<String, Refused> {
    let is_line = !text.chars().any(char::is_control) && !text.contains("=?");
    if is_line && is_short(text) {
        Ok(text.to_owned())
    } else {
        Err(Refused::Line(what))
    }
}

fn is_printable(value: &str) -> bool {
    value
        .chars()
        .all(|sign| sign.is_ascii_graphic() || sign == ' ')
}

/// Whether it can be broken into lines of a length every server takes.
fn is_short(text: &str) -> bool {
    // A word with other letters is written in pieces of its own.
    let fits = |word: &str| word.len() <= LONGEST_WORD || !word.is_ascii();
    text.len() <= LONGEST && text.split(' ').all(fits)
}

/// A text in the encoding that needs less room for it.
fn part(kind: ContentType, text: &str) -> SinglePart {
    let foreign = text.bytes().filter(|byte| !byte.is_ascii()).count();
    let encoding = if foreign > text.len() / 6 {
        ContentTransferEncoding::Base64
    } else {
        ContentTransferEncoding::QuotedPrintable
    };
    let builder = SinglePart::builder().header(kind).header(encoding);
    builder.body(text.to_owned())
}
