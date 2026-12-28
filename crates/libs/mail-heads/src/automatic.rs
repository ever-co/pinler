// SPDX-License-Identifier: Apache-2.0
//! Whether a program wrote a mail.

use mail_parser::HeaderForm;

use crate::Heads;

/// The kind of a mail that no person wrote.
///
/// The heads say for certain that a program wrote it. They do not say for certain whether it was a person's mailbox or
/// a service, so `Away` and `Received` are the likelier reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Automatic {
    /// The mailbox of a person answers while the person is away.
    Away,
    /// A service says that a mail arrived, or that it was shown.
    Received,
    /// A server says what became of a mail.
    DeliveryReport,
    /// It went to everybody on a list.
    MailingList,
}

/// The names under which servers write about mails they could not deliver.
const SERVERS: [&str; 2] = ["mailer-daemon", "postmaster"];

pub(crate) fn kind(heads: &Heads) -> Option<Automatic> {
    if let Some(kind) = report(heads.get("Content-Type")) {
        return Some(kind);
    }
    let precedence = heads.get("Precedence").unwrap_or_default();
    let is_for_many = ["bulk", "list"]
        .iter()
        .any(|word| precedence.eq_ignore_ascii_case(word));
    if is_for_many && heads.get("List-Id").is_some() {
        return Some(Automatic::MailingList);
    }
    // A program that must not be answered gives no address to answer to.
    let returns_nowhere = heads
        .get("Return-Path")
        .map(|path| matches!(path, "" | "<>"));
    if returns_nowhere == Some(true) {
        let is_server = |(left, _): (String, String)| SERVERS.contains(&left.as_str());
        let from_server = heads.sender().is_some_and(is_server);
        return Some(if from_server {
            Automatic::DeliveryReport
        } else {
            Automatic::Away
        });
    }
    match heads
        .get("Auto-Submitted")
        .filter(|value| !value.is_empty())
    {
        Some(value) => submitted(value, returns_nowhere),
        None => asks_for_no_answer(heads, precedence),
    }
}

/// Programs that say nothing about themselves still ask the programs of others not to answer. Persons never do.
fn asks_for_no_answer(heads: &Heads, precedence: &str) -> Option<Automatic> {
    let is = |word: &&str| precedence.eq_ignore_ascii_case(word);
    if is(&"list") {
        return Some(Automatic::MailingList);
    }
    if is(&"auto_reply") {
        return Some(Automatic::Away);
    }
    let suppressed = heads.get("X-Auto-Response-Suppress").unwrap_or_default();
    let is_suppressed = !matches!(suppressed.to_ascii_lowercase().as_str(), "" | "none");
    (is_suppressed || ["bulk", "junk"].iter().any(is)).then_some(Automatic::Received)
}

fn report(content_type: Option<&str>) -> Option<Automatic> {
    let parsed = HeaderForm::ContentType.parse(content_type?.as_bytes());
    let kind = parsed.value().as_content_type()?;
    let is_report = kind.ctype().eq_ignore_ascii_case("multipart")
        && kind
            .subtype()
            .is_some_and(|sub| sub.eq_ignore_ascii_case("report"));
    let about = kind.attribute("report-type").unwrap_or("delivery-status");
    let is_delivery = about.eq_ignore_ascii_case("delivery-status");
    is_report.then_some(if is_delivery {
        Automatic::DeliveryReport
    } else {
        Automatic::Received
    })
}

fn submitted(value: &str, returns_nowhere: Option<bool>) -> Option<Automatic> {
    let end = value.find([';', '(', ' ', '\t']).unwrap_or(value.len());
    let (word, rest) = value.split_at(end);
    if word.is_empty() || word.eq_ignore_ascii_case("no") {
        return None;
    }
    // A service gives its own address for answers, the mailbox of a person none. A comment can say it outright.
    let is_away = rest.to_ascii_lowercase().contains("vacation")
        || (word.eq_ignore_ascii_case("auto-replied") && returns_nowhere.is_none());
    Some(if is_away {
        Automatic::Away
    } else {
        Automatic::Received
    })
}
