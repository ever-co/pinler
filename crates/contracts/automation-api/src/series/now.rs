// SPDX-License-Identifier: Apache-2.0
//! How a series stands.

use std::collections::BTreeMap;

use ever_pinler_approvals_api::{Approval, Fingerprint};
use ever_pinler_core::problem::FieldProblem;
use ever_pinler_core::record::RecordRef;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::mails::StepId;
use crate::described::Sends;
use crate::enrol::AutomationId;

/// How a series stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SeriesNow {
    /// The automation it is.
    pub automation: AutomationId,
    /// The mark of the whole of it. Before the start it is made anew at each reading, and after that it is the one of the yes.
    pub mark: Fingerprint,
    /// Where it stands.
    pub state: SeriesState,
    /// Why it stands still. Only a [paused](SeriesState::Paused) one has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused: Option<PausedFor>,
    /// What has to be done before it can start, each at its place.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<FieldProblem>,
    /// The people.
    pub people: SeriesPeople,
    /// The mails in their order.
    pub mails: Vec<MailNow>,
}

/// Where a series stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SeriesState {
    /// It did not start.
    Draft,
    /// It runs.
    Running,
    /// Nobody goes on until somebody says so.
    Paused,
    /// Somebody ended it.
    Stopped,
    /// Everybody is through, or left.
    Finished,
}

/// Why a series is paused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PausedFor {
    /// A stable word for programs, the one of [`AutomationPaused::code`](crate::AutomationPaused::code): `by-hand`, or what the
    /// module found by itself, such as a sender that stopped.
    pub code: String,
    /// What a person reads.
    pub why: String,
    /// Since when.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
}

/// The people of a series, in numbers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SeriesPeople {
    /// How many came in.
    pub came_in: u32,
    /// How many of the snapshot did not come in, by the code of why, such as `merged` for the second id of somebody who is in
    /// already. Together with those who came in they are the whole snapshot.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub not_in: BTreeMap<String, u32>,
    /// How many are inside now.
    pub inside: u32,
    /// How many reached the end.
    pub finished: u32,
    /// How many left before the end, by the code of why, such as `answered`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub left: BTreeMap<String, u32>,
}

/// One mail of a series, in numbers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MailNow {
    /// Which one.
    pub id: StepId,
    /// Whether it goes when its time comes.
    pub stands: StepStands,
    /// What it sends now, and the mark a yes to it has. Left out while its settings miss something.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub as_it_is: Option<MailAsItIs>,
    /// How many people can still come to it: they are inside, and at a mail before.
    pub to_come: u32,
    /// How many people wait for it now. One whose mail is queued still waits.
    pub waiting: u32,
    /// To how many people it went out.
    pub sent: u32,
    /// Of how many people nobody knows whether it went to them, such as when the answer of the mail service was lost. They went
    /// on, and it is not sent to them again by itself.
    #[serde(default)]
    pub not_known: u32,
    /// To how many people it did not go, by the code of why, such as `bounced`, or the one of the [reason](WhyLeftOut::code)
    /// its owner gave.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub left_out: BTreeMap<String, u32>,
    /// Why somebody left it out for everybody who did not have it yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_out_for: Option<LeftOutFor>,
    /// When it goes to the next of them.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub next_at: Option<OffsetDateTime>,
}

/// What a mail of a series is at this moment, for the yes to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MailAsItIs {
    /// Its mark. The yes to this one mail has it as its [plan](ever_pinler_approvals_api::Covers::plan).
    pub mark: Fingerprint,
    /// The texts, the sender and the audience.
    pub sends: Sends,
}

/// What the mark of one mail is made of.
#[derive(Serialize)]
struct MarkedMail<'a> {
    record: &'a RecordRef,
    step: &'a StepId,
    sends: &'a Sends,
}

impl MailAsItIs {
    /// What the mark of a mail is made of: whose series it is in, which one it is, and everything it sends. So a yes to one
    /// mail lets no other one go, and none with other words, from another sender or to another audience.
    #[must_use]
    pub fn marked<'a>(
        record: &'a RecordRef,
        step: &'a StepId,
        sends: &'a Sends,
    ) -> impl Serialize + use<'a> {
        MarkedMail {
            record,
            step,
            sends,
        }
    }

    /// Whether a yes to this one mail is for it as it is now.
    #[must_use]
    pub fn is_still(&self, yes: &Approval) -> bool {
        let covers = yes.covers();
        covers.plan.as_ref() == Some(&self.mark) && self.sends.is_in(covers)
    }
}

/// Why a mail does not go out any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LeftOutFor {
    /// The reason.
    pub reason: WhyLeftOut,
    /// Since when.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
}

/// The reason of whoever leaves a mail out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WhyLeftOut {
    /// Its owner does not want it.
    ByOwner,
    /// Its day passed, such as in a pause.
    DayIsOver,
    /// What the series belongs to is over.
    EndIsOver,
}

impl WhyLeftOut {
    /// Every reason.
    pub const ALL: [Self; 3] = [Self::ByOwner, Self::DayIsOver, Self::EndIsOver];

    /// The word for programs, as [`MailNow::left_out`] counts it.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::ByOwner => "by-owner",
            Self::DayIsOver => "day-is-over",
            Self::EndIsOver => "end-is-over",
        }
    }
}

/// Whether a mail of a series goes when its time comes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum StepStands {
    /// It goes.
    Goes,
    /// It waits for a yes of its own, or for a new one because it is not what the yes was for any more. Nobody gets it
    /// before.
    Asks,
    /// Somebody left it out.
    LeftOut,
}
