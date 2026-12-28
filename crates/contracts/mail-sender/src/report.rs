// SPDX-License-Identifier: Apache-2.0
//! What a service tells about a mail after it took it.

use ever_pinler_mailbox_api::opaque_text;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::outgoing::{SendKey, ServiceId};

opaque_text!(
    /// The id of a report. The same report that comes twice has the same one, so it counts once.
    ReportId
);

/// What happened to a mail. That it was opened is not among them: a plugin drops that before anybody sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ReportKind {
    /// It arrived.
    Delivered,
    /// The service still tries.
    Delayed,
    /// The address does not exist or takes nothing.
    BouncedForGood,
    /// The address does not take it now.
    BouncedForNow,
    /// The person marked it as spam.
    Complained,
    /// The person left at the service.
    Unsubscribed,
    /// The person followed a link. Links are counted by us, so a sender drops it.
    Clicked,
}

impl ReportKind {
    /// Every kind.
    pub const ALL: [Self; 7] = [
        Self::Delivered,
        Self::Delayed,
        Self::BouncedForGood,
        Self::BouncedForNow,
        Self::Complained,
        Self::Unsubscribed,
        Self::Clicked,
    ];
}

/// Which mail a report is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum About {
    /// The one with our key.
    Key(SendKey),
    /// The one with this id at the service. A mail that was sent from elsewhere with the same account has only this.
    ServiceId(ServiceId),
}

/// A report of a service. It names no person: the mail had one recipient, and the sender knows whom.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Report {
    /// Its id.
    pub id: ReportId,
    /// The mail.
    pub about: About,
    /// What happened.
    pub kind: ReportKind,
    /// Whether the service tries no more after it. Only a bounce for now can say no.
    pub is_final: bool,
    /// The number of the reason of a bounce, such as `5.1.1`, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// When it happened.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_kind_of_report_is_called_opened() {
        let names = ReportKind::ALL.map(|kind| serde_json::to_string(&kind).expect("JSON"));
        assert!(names.iter().all(|name| !name.contains("open")), "{names:?}");
        assert!(serde_json::from_str::<ReportKind>("\"opened\"").is_err());
        let schema = schemars::schema_for!(ReportKind);
        let schema = serde_json::to_string(&schema).expect("JSON");
        assert!(!schema.contains("\"opened\""));
    }
}
