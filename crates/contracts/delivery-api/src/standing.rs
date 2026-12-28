// SPDX-License-Identifier: Apache-2.0
//! Where a message is, and why.

use ever_pinler_inbox_api::SentMessageId;
use ever_pinler_mail_api::MessageId;
use ever_pinler_templates_api::VersionId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::order::MessageState;
use crate::reason::BlockReason;

/// What a message waits for.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum WaitReason {
    /// For its time.
    NotYet,
    /// For a sender that is ready.
    NoSender,
    /// For the proof of the domain. Until then a sender writes to members of the workspace only.
    Testing,
    /// For a record of the domain that is missing.
    Domain,
    /// For somebody who signs in to the mail service again.
    Login,
    /// For the end of a pause of the sender.
    SenderPaused,
    /// For tomorrow: a young domain sends few mails a day.
    WarmUp,
    /// For tomorrow: the sender sent all it may today.
    DayFull,
    /// For the next hour.
    HourFull,
    /// For tomorrow: the sender wrote all the letters it may today.
    LettersFull,
    /// For tomorrow: the yes allows this many a day.
    ApprovalPace,
    /// For next week: this person got enough mail.
    PersonFull,
    /// For the hours of the sender.
    OutsideHours,
    /// For the service that receives the mail, which asked for a pause.
    ProviderSlow,
    /// For the mail service, which is busy.
    ServiceBusy,
    /// For an answer: it was handed over, and nobody knows yet whether it went out.
    Checking,
    /// For a part that did not answer whether it may go. No answer is never a yes.
    NotAnswered,
    /// For the module that owns it, which said no just now.
    NotWanted,
    /// For the end of a pause of the record it belongs to.
    PausedWithItsRecord,
    /// For a person who looks at its group: too many of the first ones failed.
    GroupHeld,
}

impl WaitReason {
    /// Every one of them.
    pub const ALL: [Self; 20] = [
        Self::NotYet,
        Self::NoSender,
        Self::Testing,
        Self::Domain,
        Self::Login,
        Self::SenderPaused,
        Self::WarmUp,
        Self::DayFull,
        Self::HourFull,
        Self::LettersFull,
        Self::ApprovalPace,
        Self::PersonFull,
        Self::OutsideHours,
        Self::ProviderSlow,
        Self::ServiceBusy,
        Self::Checking,
        Self::NotAnswered,
        Self::NotWanted,
        Self::PausedWithItsRecord,
        Self::GroupHeld,
    ];

    /// What a person reads. A word in braces is a place that whoever answers fills in, so nobody reads it as it stands here.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::NotYet => "Planned for {time}.",
            Self::NoSender => "No sender is ready.",
            Self::Testing => {
                "{address} may only write to members of this workspace until the domain is proven."
            }
            Self::Domain => "One record is missing at {domain}.",
            Self::Login => "{service} refused the sign-in.",
            Self::SenderPaused => "{address} is paused: {reason}.",
            Self::WarmUp => "{address} is in week {week} and sends {most} a day.",
            Self::DayFull => "{address} sent {most} today.",
            Self::HourFull => "{address} sent {most} this hour.",
            Self::LettersFull => "One sender writes at most {most} letters a day.",
            Self::ApprovalPace => "You approved {most} a day.",
            Self::PersonFull => "This person already got {most} mails this week.",
            Self::OutsideHours => "Goes out in the hours of {address}.",
            Self::ProviderSlow => "{provider} asks for a pause.",
            Self::ServiceBusy => "{service} is busy. The next try is at {time}.",
            Self::Checking => "Checking whether it went out.",
            Self::NotAnswered => "{part} does not answer. It is asked again at {time}.",
            Self::NotWanted => "{reason}",
            Self::PausedWithItsRecord => "Paused with its e-mail.",
            Self::GroupHeld => {
                "Too many of the first ones failed. Look at them before the rest goes out."
            }
        }
    }
}

/// Why a message did not go out and will not.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum NotSent {
    /// Something speaks against it.
    Blocked(BlockReason),
    /// The mail service refused it.
    Refused,
    /// It was handed over and no answer came back. It may have arrived.
    Unknown,
    /// Somebody stopped it.
    Stopped,
    /// It waited too long, or its last day passed.
    WaitedTooLong,
}

impl NotSent {
    /// Where the message is then.
    #[must_use]
    pub const fn state(self) -> MessageState {
        match self {
            Self::Blocked(_) => MessageState::Blocked,
            Self::Refused => MessageState::Failed,
            Self::Unknown => MessageState::Unknown,
            Self::Stopped | Self::WaitedTooLong => MessageState::Stopped,
        }
    }

    /// What a person reads. A word in braces is a place that whoever answers fills in.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::Blocked(reason) => reason.sentence(),
            Self::Refused => "{service} refused it: {reason}.",
            Self::Unknown => {
                "Nobody knows whether this went out. Look into the sent mail of {service}. It is not sent again, so nobody \
                 gets it twice."
            }
            Self::Stopped => "Somebody stopped it.",
            Self::WaitedTooLong => "Waited too long.",
        }
    }
}

/// Why a message is where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
    /// It waits for this.
    Waits(WaitReason),
    /// It does not go out.
    NotSent(NotSent),
}

/// Where a message is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MessageStanding {
    /// The message.
    pub id: SentMessageId,
    /// Where it is.
    pub state: MessageState,
    /// Why, unless it went out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Why>,
    /// The same for a person, one sentence with nothing left to fill in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sentence: Option<String>,
    /// When it is tried next, when that is known.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub until: Option<OffsetDateTime>,
    /// Since when it is there.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub since: OffsetDateTime,
    /// The number it carries. Another one than before where the service puts its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<MessageId>,
    /// The version of its text. Nothing for a text somebody typed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<VersionId>,
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::json;

    use super::*;

    #[test]
    fn a_message_that_does_not_go_out_says_where_it_ended() {
        let ends = [
            (
                NotSent::Blocked(BlockReason::Complaint),
                MessageState::Blocked,
            ),
            (NotSent::Refused, MessageState::Failed),
            (NotSent::Unknown, MessageState::Unknown),
            (NotSent::Stopped, MessageState::Stopped),
            (NotSent::WaitedTooLong, MessageState::Stopped),
        ];
        for (end, state) in ends {
            assert_eq!(end.state(), state);
            assert!(!state.has_not_left(), "{end:?}");
        }
        let blocked = NotSent::Blocked(BlockReason::Complaint);
        assert_eq!(blocked.words(), "Marked a mail as spam.");
        assert!(!NotSent::Unknown.words().contains("  "), "one line");
    }

    #[test]
    fn every_reason_has_a_sentence_and_a_name() {
        let words = WaitReason::ALL.map(WaitReason::words);
        assert!(words.iter().all(|words| !words.is_empty()));
        let different: BTreeSet<&str> = words.into_iter().collect();
        assert_eq!(
            different.len(),
            words.len(),
            "each waits for something else"
        );
        let why = Why::Waits(WaitReason::PausedWithItsRecord);
        let written = serde_json::to_value(why).expect("JSON");
        assert_eq!(written, json!({ "waits": "paused-with-its-record" }));
        let why = Why::NotSent(NotSent::Blocked(BlockReason::Country));
        let written = serde_json::to_value(why).expect("JSON");
        assert_eq!(written, json!({ "not-sent": { "blocked": "country" } }));
    }
}
