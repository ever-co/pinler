// SPDX-License-Identifier: Apache-2.0
//! A mail that is read whole.

use ever_pinler_mail_api::{Address, MessageId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::describe::FolderRole;
use crate::head::{Head, MailKey};

/// How large the text and the HTML of a mail are at most, in bytes each. What is longer is cut.
pub const PART_BYTES: usize = 1024 * 1024;

/// The longest subject, in characters. What is longer is cut.
pub const SUBJECT_LENGTH: usize = 1_000;

/// How many attachments of a mail are named at most.
pub const ATTACHMENTS: usize = 100;

/// The longest name of an attachment, in characters. What is longer is cut.
pub const ATTACHMENT_NAME_LENGTH: usize = 255;

/// The longest kind of an attachment, in characters. A longer one is none.
pub const ATTACHMENT_KIND_LENGTH: usize = 100;

/// Mails of one folder that are wanted whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadAsk {
    /// The folder they were found in.
    pub folder: FolderRole,
    /// The mails, at most [`MAILS_AT_ONCE`](crate::MAILS_AT_ONCE).
    pub mails: Vec<MailKey>,
}

/// What became of one mail that was asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ReadMail {
    /// The mail.
    Mail(Box<IncomingMail>),
    /// Somebody moved it away or removed it since its head was read, or the server numbered its mails anew. The others are
    /// read all the same.
    MailGone,
}

/// A mail somebody wrote to a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IncomingMail {
    /// Who, when, and what it answers.
    pub head: Head,
    /// What it says.
    pub content: Content,
}

/// What a mail says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Content {
    /// Words.
    Text(MailText),
    /// A report about another mail. That one may be private, so nothing of its text comes along.
    Report(DeliveryReport),
}

/// The words of a mail. They are private, so they stand in no log: printing them shows none.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MailText {
    /// The subject. Empty when it has none.
    pub subject: String,
    /// The plain text, when the mail has one. A mail of HTML alone leaves it out: the text of the HTML is made in one place
    /// for every mailbox, and never by a plugin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The HTML, when the mail has one. It is as the sender wrote it, so nobody shows it before it is cleaned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    /// Whether something was longer than its limit and is cut.
    #[serde(default)]
    pub cut: bool,
    /// What hangs on it. Only names, sizes and kinds: the contents are never read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
}

impl std::fmt::Debug for MailText {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut shown = formatter.debug_struct("MailText");
        shown.field("cut", &self.cut);
        shown.field("attachments", &self.attachments);
        shown.finish_non_exhaustive()
    }
}

/// The name of something that hangs on a mail. Printing it leaves the name out, which is private too.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Attachment {
    /// Its name, at most [`ATTACHMENT_NAME_LENGTH`] characters.
    pub name: String,
    /// How large it is, in bytes, as far as the service says it.
    pub bytes: u64,
    /// Its media type as the mail names it, in small letters, such as `application/pdf`. The sender wrote it, so it proves
    /// nothing. Left out when the mail names none, or one over [`ATTACHMENT_KIND_LENGTH`] characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

impl std::fmt::Debug for Attachment {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut shown = formatter.debug_struct("Attachment");
        shown.field("bytes", &self.bytes);
        shown.finish_non_exhaustive()
    }
}

/// A report of a mail server about a mail that was sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DeliveryReport {
    /// The number of the mail it is about, when the report says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returned: Option<MessageId>,
    /// The addresses it is about.
    pub addresses: Vec<ReportedAddress>,
}

/// What a report says of one address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReportedAddress {
    /// The address.
    pub address: Address,
    /// What happened.
    pub outcome: DeliveryOutcome,
    /// The number of the reason, such as `5.1.1`, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

/// What became of a mail for one address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum DeliveryOutcome {
    /// It did not arrive and will not.
    Failed,
    /// The server still tries.
    Delayed,
    /// It arrived.
    Delivered,
}
