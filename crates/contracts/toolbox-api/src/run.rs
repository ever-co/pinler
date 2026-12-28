// SPDX-License-Identifier: Apache-2.0
//! A run of a job, as whoever started it reads it.

use std::collections::BTreeSet;
use std::slice;

use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;

ever_pinler_core::id_type!(
    /// A run of a job.
    ToolRunId
);

/// A result without these fields: they go from the one result, or from every row of a list.
#[must_use]
pub fn without_fields(mut result: Value, names: &BTreeSet<String>) -> Value {
    let rows = match &mut result {
        Value::Array(rows) => rows.as_mut_slice(),
        one => slice::from_mut(one),
    };
    for row in rows.iter_mut().filter_map(Value::as_object_mut) {
        row.retain(|name, _| !names.contains(name));
    }
    result
}

/// How far a run is.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum RunState {
    /// It goes on.
    Working,
    /// It ended with a result.
    Found,
    /// It ended, and there is nothing to find. That is no failure.
    Nothing,
    /// It ended without an answer.
    Failed,
    /// Its time is over, or somebody it was about was erased. What was asked and what came of it are gone. That it ran and
    /// what it cost stays, so that nothing is paid twice for one key.
    Erased,
}

/// Which tool of which service answered, or was asked last.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ToolUsed {
    /// The tool, such as `example.company-find`.
    pub id: String,
    /// What people call its service.
    pub service: String,
    /// The site of the service, for the source of what is saved from the result.
    pub host: String,
}

/// Why a run ended without an answer.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct RunFailure {
    /// A stable code, such as `key_refused`, `busy`, `not_reached` (nobody was reached) or `work_failed` (the service says
    /// that its work failed).
    pub code: String,
    /// What a person reads.
    pub message: String,
    /// Whether it is known that the service did not do the work. After a lost answer it is not, and the work may be paid
    /// for: nothing tries again by itself. An answer that comes after all still wins, and the run then ends once more.
    pub outcome_known: bool,
}

/// A run of a job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct JobRun {
    /// Its id.
    pub id: ToolRunId,
    /// The key it was started with.
    pub key: String,
    /// The project it is for.
    pub project: ProjectId,
    /// The job.
    pub job: String,
    /// The record it was run for.
    pub what_for: RecordRef,
    /// How far it is.
    pub state: RunState,
    /// Which tool answered.
    pub tool: ToolUsed,
    /// The answer of the job in the form its description says: one result, or the list of them. Only with
    /// [`RunState::Found`].
    pub result: Option<Value>,
    /// Why there is none. Only with [`RunState::Failed`].
    pub failure: Option<RunFailure>,
    /// What it cost so far in US dollars, as far as the services say it. Nothing when none did.
    pub cost_usd: Option<f64>,
    /// Whether its result is about persons.
    pub personal: bool,
    /// When it started.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub started_at: OffsetDateTime,
    /// When it ended.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub finished_at: Option<OffsetDateTime>,
    /// When what was asked and what came of it are erased. A result about persons is kept 30 days. Save what has to stay
    /// before that. The run itself stays, as [`RunState::Erased`].
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub keep_until: OffsetDateTime,
}
