// SPDX-License-Identifier: Apache-2.0
//! What the suite needs of the mailbox it tests. For a real one the bench plays the server, or answers from recorded
//! exchanges.
//!
//! A bench of recorded exchanges knows which requests only read. It has to fail the test at every other one: at a command
//! that marks, moves or removes a mail, and at one that marks it by reading it. A server of its own would show such a mark in
//! [`Bench::as_it_lies`], and a recording cannot.

use std::sync::Arc;

use ever_pinler_mail_api::{Address, MessageId};
use ever_pinler_plugin_api::manifest::Manifest;
use time::OffsetDateTime;

use crate::fake::Trouble;
use crate::{AutomaticKind, DeliveryReport, FolderRole, Mailbox};

/// A mail as its sender wrote it. The bench brings it into the form the server keeps.
#[derive(Debug, Clone)]
pub struct Written {
    /// Its number. Left out for a mail that has none.
    pub number: Option<MessageId>,
    /// The mails it answers, the nearest first.
    pub answers: Vec<MessageId>,
    /// Where it names them.
    pub answers_in: AnswersIn,
    /// Who wrote it. Left out for a mail that names nobody who can be read.
    pub from: Option<Address>,
    /// The name that stands before the address of the sender. Anybody can write anything there, also an address.
    pub from_name: Option<String>,
    /// Whom it goes to, in `To`.
    pub to: Vec<Address>,
    /// Who gets a copy, in `Cc`.
    pub copies: Vec<Address>,
    /// When it arrives. Two mails can arrive in the same second, and one that is moved in can be older than the last one.
    pub at: OffsetDateTime,
    /// The marks on its envelope. Left out for a mail that has none.
    pub marks: Option<AutomaticKind>,
    /// Who says in it that the sender is who they claim to be.
    pub proven_by: ProvenBy,
    /// What it says.
    pub says: Says,
}

/// Where a mail names those it answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswersIn {
    /// The nearest in `In-Reply-To` and all of them in `References`, the oldest first.
    Both,
    /// The nearest in `In-Reply-To`, and there are no `References`.
    InReplyTo,
    /// All of them in `References`, the oldest first, and there is no `In-Reply-To`.
    References,
}

/// Who wrote the line about the sender into a mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProvenBy {
    /// There is no such line.
    Nobody,
    /// The receiving server, and the proof was good or not.
    Receiver {
        /// Whether it was good.
        is_good: bool,
    },
    /// The receiving server, and the proof was good for another domain than that of the address in `From`.
    ReceiverForAnother,
    /// The sender, in the name of some other server, and says it was good.
    Sender,
    /// The sender, in the name of the receiving server, and says it was good. Above it stands the line of that server, and it
    /// says the proof was not good.
    SenderAsReceiver,
}

/// What a mail says.
#[derive(Debug, Clone)]
pub enum Says {
    /// Words.
    Words(Words),
    /// A report about another mail.
    Report(Returned),
}

/// The words of a mail.
#[derive(Debug, Clone, Default)]
pub struct Words {
    /// The subject.
    pub subject: String,
    /// The plain text.
    pub text: Option<String>,
    /// The HTML. With a text too, both are parts of one mail.
    pub html: Option<String>,
    /// The character set of the subject and of every part.
    pub letters: Letters,
    /// What hangs on it.
    pub attached: Vec<Attached>,
}

/// A character set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Letters {
    /// `utf-8`.
    #[default]
    Utf8,
    /// `iso-8859-1`.
    Latin,
    /// `iso-2022-jp`.
    Japanese,
}

/// Something that hangs on a mail.
#[derive(Debug, Clone)]
pub struct Attached {
    /// Its name.
    pub name: String,
    /// Its media type, in the letters of the mail.
    pub kind: String,
    /// What is in it.
    pub contents: String,
}

/// A report of a server, as `multipart/report`.
#[derive(Debug, Clone)]
pub struct Returned {
    /// What it says.
    pub report: DeliveryReport,
    /// The text of the mail that came back, which hangs on it.
    pub returned_text: String,
}

/// What the suite needs of the mailbox it tests. It holds every folder the description names.
pub trait Bench: Send + Sync {
    /// The mailbox under test.
    fn mailbox(&self) -> Arc<dyn Mailbox>;

    /// The manifest of its plugin.
    fn manifest(&self) -> Manifest;

    /// The address of the mailbox.
    fn address(&self) -> Address;

    /// A mail comes into this folder behind all others, and nobody has read it. One that is older than the last one is a mail
    /// that somebody moved in.
    fn put(&self, folder: FolderRole, mail: &Written);

    /// The person opens the mail with this number in a mail program, which marks it as read.
    fn open(&self, folder: FolderRole, number: &MessageId);

    /// The person removes the mail with this number.
    fn remove(&self, folder: FolderRole, number: &MessageId);

    /// What stops the next call. After it the mailbox answers again. A server that refuses a login repeats it in its words,
    /// as some do. No, when this service has no such answer.
    fn next(&self, trouble: Trouble) -> bool;

    /// Every place that was given so far is lost. No, when that never happens. A server that numbers its mails numbers those of
    /// each folder anew, from the first one on, so an old number is now that of another mail. That can happen at every such
    /// server.
    fn lose_places(&self) -> bool;

    /// Whether this folder is gone. It comes back with its mails. No, when nobody can remove it at this service.
    fn hide_folder(&self, folder: FolderRole, is_hidden: bool) -> bool;

    /// One line for each mail in the mailbox: its folder, its number and every mark it has, such as read.
    fn as_it_lies(&self) -> Vec<String>;

    /// The login of the mailbox, in every form it has on its way to the server, such as base64. None of them may stand in an
    /// answer or an error.
    fn secrets(&self) -> Vec<String>;
}
