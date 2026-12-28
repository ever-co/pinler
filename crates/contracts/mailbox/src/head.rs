// SPDX-License-Identifier: Apache-2.0
//! What is read of every mail: who wrote, when, and what it answers.

use ever_pinler_mail_api::{Address, MessageId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::describe::FolderRole;
use crate::opaque_text;

/// How many mails a head names as answered at most.
pub const MAX_ANSWERED: usize = 50;

/// How many recipients a head names at most.
pub const MAX_RECIPIENTS: usize = 50;

opaque_text!(
    /// Where reading goes on in one folder. Whatever happens to the mails before it, every mail behind it still comes.
    Place
);
opaque_text!(
    /// A mail at the service, in the folder it was found in. A key names this one mail or none: a server may number its mails
    /// anew, and then an old key answers [`MailGone`](crate::ReadMail::MailGone) and never another mail.
    MailKey
);

/// Where a page begins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum StartAt {
    /// With the first mail that arrived at this time or later: when the mailbox was connected, or what was read last after
    /// a place was lost. The last mail then comes again, because its second is part of it, and its key can be a new one. So
    /// a reader knows a mail by its number. A mail that was moved in with an older time may be missing: only a place knows
    /// the order they came in.
    Time {
        /// The time.
        #[serde(with = "time::serde::rfc3339")]
        #[schemars(with = "String", extend("format" = "date-time"))]
        at: OffsetDateTime,
    },
    /// Where the page before ended.
    Place(Place),
}

/// A page of heads that is wanted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HeadsAsk {
    /// The folder.
    pub folder: FolderRole,
    /// Where it begins.
    pub start: StartAt,
    /// How many heads at most.
    pub limit: u16,
}

/// A page of heads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HeadsPage {
    /// The heads, in the order the mails came into the folder, the first one first. A mail that somebody moves back in counts
    /// as new there.
    pub heads: Vec<Head>,
    /// Where the next page goes on, also when this one is empty.
    pub place: Place,
    /// Whether there are more right now.
    pub more: bool,
}

/// What is read of every mail. It has no place for a subject: that is private until the mail belongs here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Head {
    /// The mail at the service.
    pub key: MailKey,
    /// Its number, the `Message-ID` that its sender gave it. Left out when it has none that can be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<MessageId>,
    /// The numbers of the mails it answers, the nearest first, at most [`MAX_ANSWERED`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<MessageId>,
    /// Who wrote it. Left out when the mail names nobody that can be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Address>,
    /// Whom it went to, those who got a copy too, at most [`MAX_RECIPIENTS`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recipients: Vec<Address>,
    /// When it arrived, as the server says it. A mail that is moved can keep its time, so it may be older than the one before
    /// it.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
    /// What kind of automatic mail it is, by the marks on its envelope. Left out for a mail of a person, and for one that
    /// only sounds automatic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automatic: Option<AutomaticKind>,
    /// Whether the receiving server says that the sender is who they claim to be.
    pub sender_proof: SenderProof,
}

/// A mail no person wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AutomaticKind {
    /// Somebody is away.
    Away,
    /// "We got your message."
    Received,
    /// A report that a mail did or did not arrive.
    DeliveryReport,
    /// A mail to a list.
    MailingList,
    /// Something else that no person wrote.
    Other,
}

/// What the receiving server says of the sender.
///
/// Anybody can write such a line into a mail they send. So [`Proven`](Self::Proven) is answered only when the mailbox knows
/// the name of its receiving server and that server wrote the line, or when the service always writes it itself. The line
/// has to speak of the domain of the address in `From`. A good line for another domain, a line that came with the mail in
/// the name of the receiving server, and an address that stands in the name of the sender prove nothing. The plugin of the
/// mailbox decides which case holds.
///
/// A plugin sees a line and not who wrote it. So a receiving server counts as known only when it takes out every line that
/// comes with a mail in its own name, or always writes its own above them. Of any other one nothing is proven.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SenderProof {
    /// The mail comes from the domain of its address in `From`.
    Proven,
    /// It does not.
    Forged,
    /// The server says nothing. A sender's address alone proves nothing.
    NotSaid,
}
