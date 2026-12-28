// SPDX-License-Identifier: Apache-2.0
//! What the suite needs of the service it tests. For a real one the other side is played from recorded exchanges.

use std::sync::Arc;

use ever_pinler_plugin_api::manifest::Manifest;
use time::OffsetDateTime;

use crate::{DomainName, MailSender, RawRequest, ReportKind, SentMail, Stream};

/// A mail as it reached the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrived {
    /// Its recipients.
    pub to: Vec<String>,
    /// Its subject, decoded.
    pub subject: String,
    /// Its text.
    pub text: String,
    /// Its HTML.
    pub html: Option<String>,
    /// Its headers beside the ones the service writes, with their values as they were given.
    pub headers: Vec<(String, String)>,
    /// The number it had when it arrived.
    pub message_id: String,
    /// The stream it took.
    pub stream: Stream,
}

/// What the service does with the next mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceAnswer {
    /// Nobody answers the call.
    NotReached,
    /// It answers what stands behind this code, and asks for this pause when [`Bench::asks_for_pauses`] says it can.
    Code(&'static str, Option<u64>),
    /// It takes the mail, and the answer is lost.
    LoseAnswer,
}

/// What the service tells in a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToldKind {
    /// Something the seam knows.
    Report(ReportKind),
    /// That a mail was opened.
    Opened,
    /// Something the seam does not know.
    Unknown,
    /// A mail somebody wrote.
    MailIn,
    /// A body nobody can read, with a good proof.
    Unreadable,
}

/// A request the service would send.
#[derive(Debug, Clone, Copy)]
pub struct TellAbout<'a> {
    /// What it tells.
    pub kind: ToldKind,
    /// The mail it is about.
    pub mail: &'a SentMail,
    /// When the service proves it.
    pub at: OffsetDateTime,
}

/// How a request is broken after it was proven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaultyRequest {
    /// One byte that the proof covers is another one.
    ChangedByte,
    /// Something the proof needs is not there.
    MissingHeader,
    /// It is proven with another secret.
    OtherSecret,
}

/// What the suite needs of the service it tests, on the clock of `TEST_NOW`.
pub trait Bench: Send + Sync {
    /// The service under test.
    fn sender(&self) -> Arc<dyn MailSender>;

    /// The manifest of its plugin.
    fn manifest(&self) -> Manifest;

    /// What the service does with the next mail. After it the service takes every mail again. No, when this service has no
    /// such answer.
    fn next(&self, answer: ServiceAnswer) -> bool;

    /// Every mail that reached the service, in their order.
    fn arrived(&self) -> Vec<Arrived>;

    /// How many calls to send reached the service, whether it took the mail or not.
    fn calls(&self) -> usize;

    /// Whether the service says how long to wait when it is asked too often. When it says nothing, the plugin names no
    /// pause either: a made-up one would hide the plan of the sender.
    fn asks_for_pauses(&self) -> bool {
        true
    }

    /// A domain with one record that is there, one that is missing and one with another value, when
    /// [`tells_other_values`](Bench::tells_other_values) says so. Nothing for a service that checks no domains.
    fn domain(&self) -> Option<DomainName>;

    /// Whether the service says that another value stands in the place of a record. One that only says "not right" answers
    /// no, and its plugin never says more than the service did.
    fn tells_other_values(&self) -> bool {
        true
    }

    /// A request with a good proof. Nothing for what this service never sends.
    fn request(&self, about: TellAbout<'_>) -> Option<RawRequest>;

    /// The same request, broken. Nothing where the proof of this service does not cover that.
    fn broken(&self, about: TellAbout<'_>, fault: FaultyRequest) -> Option<RawRequest>;

    /// The key of the account and the secrets of its requests. None of them may stand in an answer or an error.
    fn secrets(&self) -> Vec<String>;
}
