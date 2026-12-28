// SPDX-License-Identifier: Apache-2.0
//! Looking a mail up after its answer was lost.
//!
//! Every answer here is about one account. The caller keeps a mark of the connection beside each mail it hands over, one
//! that changes when anything of the connection is saved again, and asks only while the mark is the same. Another account
//! has never heard of the mail: its "not sent" is true and makes a second one. The same holds for a repeat with the same
//! key, see [`Repeats`](crate::Repeats).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::outgoing::{SendKey, SentMail};

/// A mail that may have gone out, asked of the connection it was handed over with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FindAsk {
    /// The key it was handed over with.
    pub key: SendKey,
    /// When it was handed over for the first time.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub since: OffsetDateTime,
}

/// What the service knows of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Found {
    /// It went out.
    Sent(SentMail),
    /// The service has no mail with this key. That is sure only after the time of [`LookUp`](crate::LookUp).
    NotSent,
    /// The service cannot tell. This is the careful answer: a wrong "not sent" makes a second mail.
    CannotSay,
}
