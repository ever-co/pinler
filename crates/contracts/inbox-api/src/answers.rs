// SPDX-License-Identifier: Apache-2.0
//! How many people answered, and whether anybody would have seen it.
//!
//! What counts is said once, here, for every part that shows such a figure. An answer comes from a person and never from a
//! program. It answers a mail that is known, or was noted for one. A person counts once for each thing that is asked about,
//! however often they write, with the class of their first answer as it is sorted now.

use std::collections::BTreeMap;

use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::class::AnswerClass;
use crate::sent::{GroupId, SenderId};

/// How many things one call asks about at most.
pub const MAX_ABOUT: usize = 50;

/// How many senders one call names at most.
pub const MAX_SENDERS: usize = 20;

/// What the answers belong to.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum AnswersAbout {
    /// A record: one e-mail, one letter, one automation.
    Record(RecordRef),
    /// Messages that went out together.
    Group(GroupId),
    /// One version of a text, as a record of the module that keeps it.
    Version(RecordRef),
}

/// Whose answers are wanted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskAnswers {
    /// The project.
    pub project: ProjectId,
    /// What they belong to, at most [`MAX_ABOUT`].
    pub about: Vec<AnswersAbout>,
}

/// Why a figure of answers says nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum NotMeasured {
    /// Nobody ever read the address the answers go to.
    NobodyReads,
    /// No mail of it went out that is known here.
    NothingSent,
}

/// From when on a figure of answers counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Measured {
    /// Answers were read since then. It may be later than the first mail.
    Since {
        /// When.
        #[serde(with = "time::serde::rfc3339")]
        #[schemars(with = "String", extend("format" = "date-time"))]
        at: OffsetDateTime,
    },
    /// Not at all. A page says "not measured" and never 0.
    Not(NotMeasured),
}

/// The people who answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Answers {
    /// What they answered.
    pub about: AnswersAbout,
    /// How many they are, those who are not sorted too.
    pub people: u32,
    /// How many of each class, where the sorting is sure. A class nobody has is left out.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub classes: BTreeMap<AnswerClass, u32>,
    /// How many are not sorted, or not for sure.
    pub not_sorted: u32,
    /// From when on this counts.
    pub measured: Measured,
}

/// Whose addresses are asked about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskCoverage {
    /// The project.
    pub project: ProjectId,
    /// The senders, at most [`MAX_SENDERS`].
    pub senders: Vec<SenderId>,
}

/// The time in which answers were read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadSpan {
    /// Since when.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub since: OffsetDateTime,
    /// Until when everything was seen. An automation waits with its next mail when that is too long ago.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub until: OffsetDateTime,
}

/// Whether the answers to a sender are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Coverage {
    /// The sender.
    pub sender: SenderId,
    /// When they were read. Left out when nobody ever did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read: Option<ReadSpan>,
}
