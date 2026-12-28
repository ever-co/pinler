// SPDX-License-Identifier: Apache-2.0
//! The service `campaigns.activities@1`: what a module asks about a record of its own that stands in a campaign.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError, Nothing};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::part::{CampaignId, CampaignRowId};

/// How many records one question names at most.
pub const MAX_PLACES: usize = 100;

/// The longest key, in characters.
pub const KEY_LENGTH: usize = 200;

/// The longest sentence about a row that stands still, in characters.
pub const WORDS_LENGTH: usize = 300;

ever_pinler_core::id_type!(
    /// Room in a budget that somebody holds until it is known what was spent.
    SpendPlaceId
);

/// A record to put into the draft of a campaign.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AttachRecord {
    /// The project.
    pub project: ProjectId,
    /// The campaign.
    pub campaign: CampaignId,
    /// The record. The kind of row is the one its module declared for this kind of record.
    pub record: RecordRef,
    /// When it goes out, if that is known.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub at: Option<OffsetDateTime>,
    /// Who asks.
    pub actor: Actor,
}

/// A record that leaves the draft it stands in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DetachRecord {
    /// The record.
    pub record: RecordRef,
    /// Who asks.
    pub actor: Actor,
}

/// The question in which campaigns records stand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskPlaces {
    /// The project.
    pub project: ProjectId,
    /// The records, at most [`MAX_PLACES`].
    pub records: Vec<RecordRef>,
}

/// A record in a campaign that is not over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CampaignPlace {
    /// The record.
    pub record: RecordRef,
    /// The campaign.
    pub campaign: CampaignId,
    /// Its name.
    pub name: String,
    /// The page of the plan, below the address of the project.
    pub address: String,
    /// Whether a yes holds the record, so that it is changed through the campaign.
    pub is_held: bool,
}

/// How a record goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum News {
    /// It began.
    Goes,
    /// It did what it was there for. What waits for it may go now.
    Done,
    /// It stands still, and a person can do something about it. The sentence says what.
    Held(String),
}

/// What a module tells about a record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TellRow {
    /// The record.
    pub record: RecordRef,
    /// How it goes.
    pub news: News,
    /// Since when.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
}

/// The question whether something that costs may begin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MaySpend {
    /// One key is one place, however often it is asked.
    pub key: String,
    /// The record the money is for.
    pub record: RecordRef,
    /// What it is, as a line of the costs shows it: "Personal lines for 40 people".
    pub what: String,
    /// The most it can cost, in millionths of a US dollar.
    pub most_micros: u64,
}

/// What was spent in the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Spent {
    /// The place that was held for it.
    pub place: SpendPlaceId,
    /// What it cost, in millionths of a US dollar. Nothing when nobody knows, and then it counts as the most it could.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub micros: Option<u64>,
}

impl AskPlaces {
    /// Refuses more than [`MAX_PLACES`] records. Whoever implements [`CampaignActivities`] asks this first.
    pub fn check(&self) -> Answer<()> {
        if self.records.len() <= MAX_PLACES {
            return Ok(());
        }
        let count = self.records.len();
        let log = format!("{count} records, and at most {MAX_PLACES} are answered");
        Err(CallError::permanent("too_many", log))
    }
}

impl MaySpend {
    /// Refuses a wrong key. Whoever implements [`CampaignActivities`] asks this first.
    pub fn check(&self) -> Answer<()> {
        if (1..=KEY_LENGTH).contains(&self.key.chars().count()) {
            return Ok(());
        }
        let log = format!("a place needs a key of 1 to {KEY_LENGTH} characters");
        Err(CallError::permanent("wrong_key", log))
    }
}

contract! {
    /// The campaigns of a workspace, for the modules whose records stand in them.
    pub trait CampaignActivities = "campaigns.activities" @ 1, Service {
        /// Puts a record into the draft of a campaign. One that is in it already stays where it is.
        fn attach(in transaction, AttachRecord) -> Result<CampaignRowId, Problem> as "attach", resend Safe;
        /// Takes a record out of the draft it stands in. One that is in none is fine. Refused while a yes holds it.
        fn detach(in transaction, DetachRecord) -> Result<Nothing, Problem> as "detach", resend Safe;
        /// The campaigns that are not over and hold these records. A record in none is left out.
        fn places(AskPlaces) -> Vec<CampaignPlace> as "places", resend Safe;
        /// Says how a record goes, in the transaction that changed it. The same said twice is once, and a record in no
        /// campaign is fine.
        fn tell(in transaction, TellRow) -> Nothing as "tell", resend Safe;
        /// Holds room in the budget for the most something can cost, once for each key. Refused with `budget_used_up`. A
        /// record in no campaign and a campaign without a budget always get a place.
        fn may_spend(in transaction, MaySpend) -> Result<SpendPlaceId, Problem> as "may-spend", resend Safe;
        /// Says what was spent and gives the rest back. Said twice, the first answer counts.
        fn spent(in transaction, Spent) -> Nothing as "spent", resend Safe;
    }
}
