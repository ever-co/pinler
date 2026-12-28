// SPDX-License-Identifier: Apache-2.0
//! What a mail service can do.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::report::ReportKind;

/// The largest mail any description may name, in bytes.
const MOST_BYTES: u64 = 50 * 1024 * 1024;

/// The longest time a request of a service may be old, in minutes. The slowest service repeats one for a day.
const MOST_WINDOW: u32 = 48 * 60;

/// The longest time "not sent" may stay unsure, in minutes.
const MOST_UNSURE: u32 = 24 * 60;

/// Which way a mail takes at the service, so that a complaint about one kind does not slow the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Stream {
    /// A mail one person waits for.
    Service,
    /// A mail to many.
    Bulk,
}

/// How a request of the service is proven, beside the secret in its address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum CallbackProof {
    /// It signs each request with its time.
    Signed {
        /// How many minutes old a request may be: 5, unless the service documents another time, and two days at the
        /// most. The mark of a request is kept for longer than that.
        window_minutes: u32,
    },
    /// It sends a name and a password that we gave it.
    SharedSecret,
}

/// Whether the same mail may be handed over twice with the same key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Repeats {
    /// No: a second call makes a second mail.
    NotSafe,
    /// Yes, for some hours after the first call, and only at the account of that call: another one does not know the key.
    /// The caller compares the mark it kept of the connection, as for a look-up ([`FindAsk`](crate::FindAsk)).
    Safe {
        /// How many.
        hours: u32,
    },
}

/// Whether the service can say if a mail with our key went out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum LookUp {
    /// It cannot.
    CannotSay,
    /// It can.
    Finds {
        /// How many minutes after the call "not sent" is sure. Before that a search may lag behind, and a repeat could make
        /// a second mail.
        sure_after_minutes: u32,
    },
}

/// What a mail service can do, and its limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SenderDescription {
    /// The streams it has. A service with one way for everything names both.
    pub streams: Vec<Stream>,
    /// The reports it sends. Empty when bounces come only as mails.
    pub reports: Vec<ReportKind>,
    /// How a request of the service is proven. Left out when it sends none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callback: Option<CallbackProof>,
    /// Whether the same key is safe.
    pub repeats: Repeats,
    /// Whether it can look a mail up.
    pub look_up: LookUp,
    /// Whether it takes mail in for a project.
    pub takes_mail_in: bool,
    /// Whether our `Message-ID` arrives. Where it does not, [`SentMail`](crate::SentMail) names the one that went out.
    pub keeps_message_id: bool,
    /// The largest mail, in bytes.
    pub largest_mail: u64,
    /// The most mails a second, when the service says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most_a_second: Option<u32>,
    /// The most mails a day, when the service says it, as the account of a person has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most_a_day: Option<u32>,
    /// Whether it can say which DNS records a domain needs.
    pub checks_domains: bool,
}

/// What contradicts itself in a description, as sentences for a test.
#[must_use]
pub fn description_problems(description: &SenderDescription) -> Vec<String> {
    let mut problems = ways_and_reports(description);
    problems.extend(limits(description));
    problems
}

fn ways_and_reports(description: &SenderDescription) -> Vec<String> {
    let mut problems = Vec::new();
    if description.streams.is_empty() {
        problems.push("it has no stream".to_owned());
    }
    if has_twice(&description.streams) {
        problems.push("it names a stream twice".to_owned());
    }
    if has_twice(&description.reports) {
        problems.push("it names a report twice".to_owned());
    }
    let sends_requests = !description.reports.is_empty() || description.takes_mail_in;
    if sends_requests && description.callback.is_none() {
        problems.push("it does not say how its requests are proven".to_owned());
    }
    if !sends_requests && description.callback.is_some() {
        problems.push("it proves requests that it never sends".to_owned());
    }
    problems
}

fn limits(description: &SenderDescription) -> Vec<String> {
    let mut problems = Vec::new();
    if let Some(CallbackProof::Signed { window_minutes }) = description.callback
        && !(1..=MOST_WINDOW).contains(&window_minutes)
    {
        problems.push(format!("a request is 1 to {MOST_WINDOW} minutes old"));
    }
    if description.repeats == (Repeats::Safe { hours: 0 }) {
        problems.push("a repeat is safe for no time".to_owned());
    }
    if let LookUp::Finds { sure_after_minutes } = description.look_up
        && sure_after_minutes > MOST_UNSURE
    {
        problems.push(format!("a search is sure within {MOST_UNSURE} minutes"));
    }
    if !(1..=MOST_BYTES).contains(&description.largest_mail) {
        problems.push(format!("the largest mail has 1 to {MOST_BYTES} bytes"));
    }
    if [description.most_a_second, description.most_a_day].contains(&Some(0)) {
        problems.push("it sends nothing".to_owned());
    }
    problems
}

fn has_twice<T: PartialEq>(list: &[T]) -> bool {
    let is_repeated =
        |(place, one): (usize, &T)| list.iter().take(place).any(|before| before == one);
    list.iter().enumerate().any(is_repeated)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A service that can do everything.
    pub(crate) fn able() -> SenderDescription {
        SenderDescription {
            streams: vec![Stream::Service, Stream::Bulk],
            reports: ReportKind::ALL.to_vec(),
            callback: Some(CallbackProof::Signed { window_minutes: 5 }),
            repeats: Repeats::Safe { hours: 24 },
            look_up: LookUp::Finds {
                sure_after_minutes: 15,
            },
            takes_mail_in: true,
            keeps_message_id: true,
            largest_mail: MOST_BYTES,
            most_a_second: Some(10),
            most_a_day: None,
            checks_domains: true,
        }
    }

    fn plain() -> SenderDescription {
        SenderDescription {
            streams: vec![Stream::Service],
            reports: Vec::new(),
            callback: None,
            repeats: Repeats::NotSafe,
            look_up: LookUp::CannotSay,
            takes_mail_in: false,
            keeps_message_id: false,
            largest_mail: 1,
            most_a_second: None,
            most_a_day: Some(1),
            checks_domains: false,
        }
    }

    #[test]
    fn a_service_that_can_everything_and_one_that_can_little_are_sound() {
        assert_eq!(description_problems(&able()), [] as [&str; 0]);
        assert_eq!(description_problems(&plain()), [] as [&str; 0]);
    }

    #[test]
    fn a_description_that_contradicts_itself_is_found() {
        let doubled = SenderDescription {
            streams: vec![Stream::Bulk, Stream::Bulk],
            reports: vec![ReportKind::Delivered, ReportKind::Delivered],
            callback: None,
            ..able()
        };
        assert_eq!(description_problems(&doubled).len(), 3);
        let idle = SenderDescription {
            streams: Vec::new(),
            callback: Some(CallbackProof::SharedSecret),
            ..plain()
        };
        assert_eq!(description_problems(&idle).len(), 2);
    }

    #[test]
    fn each_limit_is_named() {
        let none = SenderDescription {
            callback: Some(CallbackProof::Signed { window_minutes: 0 }),
            repeats: Repeats::Safe { hours: 0 },
            look_up: LookUp::Finds {
                sure_after_minutes: MOST_UNSURE + 1,
            },
            largest_mail: 0,
            most_a_second: Some(0),
            ..able()
        };
        assert_eq!(description_problems(&none).len(), 5);
        let over = SenderDescription {
            callback: Some(CallbackProof::Signed {
                window_minutes: MOST_WINDOW + 1,
            }),
            largest_mail: MOST_BYTES + 1,
            ..able()
        };
        assert_eq!(description_problems(&over).len(), 2);
    }
}
