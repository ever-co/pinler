// SPDX-License-Identifier: Apache-2.0
//! Starting and recording runs, and what alerts and content read of them.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_data_api::{
    Observation, Observed, Recommendation, RunId, RunStatus, ScheduleId,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use time::OffsetDateTime;

/// The supplier of what Pinler records itself: a listing removed, a reply, a weekly digest.
pub const PINLER: &str = "pinler";

/// The most runs one question by id names.
pub const MAX_IDS: usize = 100;

/// The longest key of a request.
pub const LONGEST_KEY: usize = 200;

/// A run a person or a module starts. The supplier is asked later, by the jobs of the module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartRun {
    /// The project.
    pub project: ProjectId,
    /// The supplier.
    pub provider: String,
    /// Its operation.
    pub capability: String,
    /// The values of its form.
    pub input: Map<String, Value>,
    /// The key of the request, 1 to [`LONGEST_KEY`] characters: a repeat with it answers the run as it is now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// Something Pinler observed itself, kept as a completed run of [`PINLER`] that an alert can name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecordRun {
    /// The id the caller chose. A second record with it changes nothing.
    pub id: RunId,
    /// The project.
    pub project: ProjectId,
    /// What was observed, such as `listing-check` or `outreach-reply`.
    pub capability: String,
    /// What the series is made from, such as `thread:<id>`: runs with one key are compared with each other.
    pub series_key: String,
    /// What it was about.
    pub input: Map<String, Value>,
    /// What was observed, in order. May be empty.
    pub observations: Vec<Observation>,
    /// What to do, in order, each with the places of the observations that show it. Each one becomes an open action
    /// of the project, as the recommendations of a supplier's run do. May be empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recommendations: Vec<Recommendation>,
    /// When it was observed: the start and the end of the run.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
    /// The kind of alert it may raise, such as `listing-removed`. It travels in the event of the finished run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<String>,
}

impl RecordRun {
    /// Refuses a record without capability or series key, or with a recommendation that names an observation it
    /// does not have, for the log.
    pub fn check(&self) -> Answer<()> {
        let refused = |log: String| Err(CallError::permanent("invalid_record", log));
        let blank = self.capability.trim().is_empty() || self.series_key.trim().is_empty();
        if blank {
            return refused("a record needs a capability and a series key".to_owned());
        }
        let observed = u64::try_from(self.observations.len()).unwrap_or(u64::MAX);
        let evidence = self
            .recommendations
            .iter()
            .flat_map(|one| one.evidence.iter());
        if let Some(place) = evidence.copied().find(|place| *place >= observed) {
            return refused(format!(
                "a recommendation names observation {place} of {observed}"
            ));
        }
        Ok(())
    }
}

/// A run without its findings.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct RunHeader {
    /// The run.
    pub id: RunId,
    /// Its project.
    pub project: ProjectId,
    /// The supplier.
    pub provider: String,
    /// The operation.
    pub capability: String,
    /// The schedule that started it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<ScheduleId>,
    /// Where it stands.
    pub status: RunStatus,
    /// Its series.
    pub series: String,
    /// When it was stored.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub created_at: OffsetDateTime,
    /// When it ended.
    #[serde(
        default,
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub completed_at: Option<OffsetDateTime>,
}

/// Refuses more than [`MAX_IDS`] ids, for the log.
pub fn check_ids(ids: &[RunId]) -> Answer<()> {
    if ids.len() <= MAX_IDS {
        return Ok(());
    }
    let log = format!("{} runs, and at most {MAX_IDS} are answered", ids.len());
    Err(CallError::permanent("too_many", log))
}

/// The one rank finding of a run, with the members of its details as stored, whatever their type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RankFinding {
    /// Its position among the findings of the run.
    pub position: u32,
    /// Its value: the place, when it is a number.
    pub value: Option<Observed>,
    /// `details.market`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market: Option<Value>,
    /// `details.country`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<Value>,
    /// `details.language`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<Value>,
    /// `details.device`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<Value>,
    /// `details.observedAt`, the time as the supplier wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_at: Option<Value>,
    /// `details.supplierSearchId`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_id: Option<Value>,
}

/// The rank findings of a run, for an alert on a changed place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RankEvidence {
    /// The run.
    pub run: RunId,
    /// How many findings of kind `rank` it has.
    pub ranks: u64,
    /// The finding, when there is exactly one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub single: Option<RankFinding>,
}

impl RankEvidence {
    /// The rank findings among the findings of a run.
    #[must_use]
    pub fn of(run: RunId, observations: &[Observation]) -> Self {
        let places = observations.iter().enumerate();
        let ranks: Vec<(usize, &Observation)> =
            places.filter(|(_, one)| one.kind == "rank").collect();
        let single = match ranks.as_slice() {
            [(position, finding)] => Some(RankFinding::of(*position, finding)),
            _ => None,
        };
        Self {
            run,
            ranks: u64::try_from(ranks.len()).unwrap_or(u64::MAX),
            single,
        }
    }
}

impl RankFinding {
    fn of(position: usize, finding: &Observation) -> Self {
        let details = finding.details.as_ref();
        let member = |name: &str| details.and_then(|details| details.get(name)).cloned();
        Self {
            position: u32::try_from(position).unwrap_or(u32::MAX),
            value: finding.value.clone(),
            market: member("market"),
            country: member("country"),
            language: member("language"),
            device: member("device"),
            observed_at: member("observedAt"),
            search_id: member("supplierSearchId"),
        }
    }
}

/// The completed run of a series before a moment.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct PreviousAsked {
    /// The project.
    pub project: ProjectId,
    /// The series.
    pub series: String,
    /// Completed before this moment.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub before: OffsetDateTime,
}

/// The newest completed run of an operation.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct NewestAsked {
    /// The project.
    pub project: ProjectId,
    /// The operation.
    pub capability: String,
}
