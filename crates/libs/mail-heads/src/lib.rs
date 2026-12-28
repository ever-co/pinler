// SPDX-License-Identifier: Apache-2.0
//! Reads what the heads of a mail say: its number, which mails it answers, whether a program wrote it and whether the
//! receiving server proved its sender. A delivery report is read down to the address, the code and the number of the
//! mail that came back.
//!
//! Mailboxes are private, so nothing here gives back a subject, a name or a word of a text.
//!
//! ```
//! use ever_pinler_mail_heads::{Automatic, Facts, Proof, TakenInBy};
//!
//! let heads = [
//!     ("Message-ID", "<7@example.com>"),
//!     ("In-Reply-To", "<2@example.com>"),
//!     ("References", "<1@example.com> <2@example.com>"),
//!     ("Auto-Submitted", "auto-replied"),
//!     ("From", "ana@example.com"),
//!     ("Authentication-Results", "mx.example.org; dmarc=pass"),
//! ];
//! let facts = Facts::of(heads, TakenInBy::Named(&["mx.example.org"]));
//! assert_eq!(facts.number.as_deref(), Some("<7@example.com>"));
//! assert_eq!(facts.answers, ["<2@example.com>", "<1@example.com>"]);
//! assert_eq!(facts.automatic, Some(Automatic::Away));
//! assert_eq!(facts.proof, Proof::Proven);
//! assert_eq!(Facts::of(heads, TakenInBy::Unknown).proof, Proof::NotSaid);
//! ```

mod automatic;
mod numbers;
mod proof;
mod returned;

use mail_parser::MessageParser;

pub use automatic::Automatic;
pub use proof::{Proof, TakenInBy};
pub use returned::{Outcome, Returned, returned};

/// The heads that are read. A mailbox need not be asked for others.
pub const HEADS: [&str; 11] = [
    "Message-ID",
    "In-Reply-To",
    "References",
    "From",
    "Auto-Submitted",
    "Return-Path",
    "Precedence",
    "X-Auto-Response-Suppress",
    "List-Id",
    "Content-Type",
    "Authentication-Results",
];
/// Heads after this many bytes are not read.
const LARGEST_HEADS: usize = 256 * 1024;

/// What the heads of a mail say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// `<left@right>`, as other mails name it.
    pub number: Option<String>,
    /// The mails it answers, at most 50: the one it answers directly, then the older ones, the newest first.
    pub answers: Vec<String>,
    /// Which program wrote it. `None`: a person, or nothing says otherwise.
    pub automatic: Option<Automatic>,
    /// Whether the address of the sender is genuine.
    pub proof: Proof,
}

impl Facts {
    /// Reads heads that stand in a list, in the order of the mail. Of a head that stands twice the first counts, and of
    /// the results of servers the first that the one named here wrote.
    pub fn of<'a>(
        heads: impl IntoIterator<Item = (&'a str, &'a str)>,
        taken_in_by: TakenInBy<'_>,
    ) -> Self {
        let mut found = Heads::default();
        for (name, value) in heads {
            let is_named = |head: &&str| head.eq_ignore_ascii_case(name.trim());
            let place = HEADS.iter().position(is_named);
            let slot = place.and_then(|place| found.0.get_mut(place));
            let Some(slot) = slot.filter(|slot| slot.is_none()) else {
                continue;
            };
            let value = unfolded(value);
            let counts = !is_named(&proof::RESULTS) || taken_in_by.wrote(&value);
            *slot = counts.then_some(value);
        }
        Self {
            number: found.get("Message-ID").and_then(numbers::first),
            answers: numbers::answered(found.get("In-Reply-To"), found.get("References")),
            automatic: automatic::kind(&found),
            proof: proof::of(&found, taken_in_by),
        }
    }

    /// Reads the heads at the start of a mail.
    pub fn of_mail(mail: &[u8], taken_in_by: TakenInBy<'_>) -> Self {
        let heads = mail.get(..LARGEST_HEADS).unwrap_or(mail);
        let read = MessageParser::new().parse_headers(heads);
        let pairs: Vec<_> = read
            .iter()
            .flat_map(|mail| mail.headers().iter())
            .map(|head| (head.raw_name(), String::from_utf8_lossy(head.raw_value())))
            .collect();
        let pairs = pairs.iter().map(|(name, value)| (*name, value.as_ref()));
        Self::of(pairs, taken_in_by)
    }
}

/// The values of [`HEADS`], in their order.
#[derive(Default)]
struct Heads([Option<String>; HEADS.len()]);

impl Heads {
    fn get(&self, name: &str) -> Option<&str> {
        let place = HEADS.iter().position(|head| *head == name)?;
        self.0.get(place)?.as_deref()
    }

    /// What stands before and behind the `@` of the only sender, in small letters.
    fn sender(&self) -> Option<(String, String)> {
        let parsed = mail_parser::HeaderForm::Addresses.parse(self.get("From")?.as_bytes());
        let list = parsed.value().as_address()?;
        let mut senders = list.mailboxes();
        let first = senders.next()?.address()?.to_ascii_lowercase();
        let (left, domain) = first.rsplit_once('@')?;
        let is_only = senders.next().is_none();
        is_only.then(|| (left.to_owned(), domain.to_owned()))
    }
}

/// A head on one line.
fn unfolded(value: &str) -> String {
    let (value, _) = value.split_at(value.floor_char_boundary(LARGEST_HEADS));
    value.replace(['\r', '\n'], "").trim().to_owned()
}
