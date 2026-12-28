// SPDX-License-Identifier: Apache-2.0
//! A person in an audience.

use ever_pinler_core::id::ContactId;
use ever_pinler_core::language::Language;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::proof::NoConsent;

ever_pinler_core::id_type!(
    /// A list people join, such as a newsletter.
    AudienceId
);
ever_pinler_core::id_type!(
    /// One person in one audience. They sort by the time people joined.
    MembershipId
);
ever_pinler_core::id_type!(
    /// One time somebody confirmed. Whoever leaves and comes back confirms again, and that is another one.
    ConfirmationId
);

/// Where a person stands in an audience.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum MembershipState {
    /// They signed up and did not confirm yet.
    Pending,
    /// They get the mail.
    Subscribed,
    /// They left.
    Unsubscribed,
    /// Their address takes no mail.
    Bounced,
    /// They marked a mail as spam.
    Complained,
    /// Somebody put them away.
    Archived,
    /// They came with an import that says nothing usable about their consent.
    Ineligible,
}

impl MembershipState {
    /// Why somebody in this state gets no mail, or nothing when they do.
    #[must_use]
    pub const fn missing(self) -> Option<NoConsent> {
        match self {
            Self::Subscribed => None,
            Self::Pending => Some(NoConsent::WaitingToConfirm),
            Self::Unsubscribed => Some(NoConsent::Left),
            Self::Bounced => Some(NoConsent::Bounced),
            Self::Complained => Some(NoConsent::Complained),
            Self::Archived => Some(NoConsent::Archived),
            Self::Ineligible => Some(NoConsent::NoUsableConsent),
        }
    }
}

/// A person in an audience, as it is now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Membership {
    /// The membership.
    pub id: MembershipId,
    /// The audience.
    pub audience: AudienceId,
    /// The person.
    pub contact: ContactId,
    /// Where they stand.
    pub state: MembershipState,
    /// The language they chose for this audience, when they did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    /// Since when they stand there.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub since: OffsetDateTime,
}
