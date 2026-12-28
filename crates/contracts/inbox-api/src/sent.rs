// SPDX-License-Identifier: Apache-2.0
//! A mail that went out, as far as a conversation has to know it.
//!
//! The module `delivery` makes these ids. They stand here because its contract builds on this one, and not the other way
//! round. `ever-pinler-delivery-api` passes them on, so whoever only sends does not need this crate.

use ever_pinler_core::record::RecordRef;
use ever_pinler_mail_api::MessageId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

ever_pinler_core::id_type!(
    /// A sender of a project: a name with an address that mails go out from.
    SenderId
);
ever_pinler_core::id_type!(
    /// One message of `delivery` to one person.
    SentMessageId
);
ever_pinler_core::id_type!(
    /// Messages that went out together, such as one e-mail to an audience.
    GroupId
);

/// A mail that went out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SentMail {
    /// The message.
    pub id: SentMessageId,
    /// The number it carries, by which an answer names it. Left out while the service has not said it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<MessageId>,
    /// Who it went out from.
    pub sender: SenderId,
    /// The messages it went out with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<GroupId>,
    /// The version of the text it holds, as a record of the module that keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<RecordRef>,
    /// When it went out.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
}

/// The id a test gives a sent mail.
#[cfg(test)]
pub(crate) const fn sent(number: u128) -> SentMessageId {
    SentMessageId(uuid::Uuid::from_u128(number))
}
