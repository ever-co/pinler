// SPDX-License-Identifier: Apache-2.0
//! A stored run with everything it found.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_provider_api::{Cost, Observation, Recommendation};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use time::OffsetDateTime;

use crate::ids::{RunId, ScheduleId};

/// The most runs one question of completed runs answers.
pub const MAX_RUNS: u32 = 200;

/// Where a run stands.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    /// Stored, waiting for its turn.
    Queued,
    /// The supplier is being asked.
    Running,
    /// Its findings are stored.
    Completed,
    /// It ended without findings, with a sentence.
    Failed,
}

/// A run as it is stored. Findings and recommendations come back complete, in stored order and unchanged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Run {
    /// Its id.
    pub id: RunId,
    /// The project it ran for.
    pub project: ProjectId,
    /// The supplier, such as `page-audit`, or `pinler` for what Pinler recorded itself.
    pub provider: String,
    /// The operation of the supplier, such as `answers` or `backlinks`.
    pub capability: String,
    /// The values of the supplier's form.
    pub input: Map<String, Value>,
    /// The series: SHA-256 hex over the settings that make two runs comparable.
    pub series: String,
    /// Where it stands.
    pub status: RunStatus,
    /// The schedule that started it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<ScheduleId>,
    /// The sentence of a failed run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// What it found, in order. A finding is known by its position, counted from 0.
    pub observations: Vec<Observation>,
    /// What to do about it, each pointing at findings by position.
    pub recommendations: Vec<Recommendation>,
    /// What the supplier charged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<Cost>,
    /// When it was stored, to the microsecond.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub created_at: OffsetDateTime,
    /// When the supplier was asked.
    #[serde(
        default,
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub started_at: Option<OffsetDateTime>,
    /// When it ended.
    #[serde(
        default,
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub completed_at: Option<OffsetDateTime>,
}

/// One run of a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct RunAsked {
    /// The project.
    pub project: ProjectId,
    /// The run.
    pub run: RunId,
}

/// Which time completed runs are ordered by, the newest first and then by id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunOrder {
    /// When they completed.
    Completion,
    /// When they were stored.
    Creation,
}

/// The newest completed runs of some operations.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct CompletedRunsAsked {
    /// The project.
    pub project: ProjectId,
    /// Only these operations, such as `keywords` and `keyword-gap`. Empty for none.
    pub capabilities: Vec<String>,
    /// The order.
    pub order: RunOrder,
    /// How many at most, 1 to [`MAX_RUNS`].
    pub limit: u32,
}

impl CompletedRunsAsked {
    /// Refuses a limit out of range. Whoever implements the contract asks this first.
    pub fn check(&self) -> Answer<()> {
        if (1..=MAX_RUNS).contains(&self.limit) {
            return Ok(());
        }
        let log = format!("{} runs, and 1 to {MAX_RUNS} are answered", self.limit);
        Err(CallError::permanent("out_of_range", log))
    }
}

/// The refusal for a run that does not exist, belongs to another project or to another workspace.
#[must_use]
pub fn run_not_found() -> Problem {
    Problem::not_found("Run was not found.")
}
