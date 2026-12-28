// SPDX-License-Identifier: Apache-2.0
//! One run of a tool: what it was given, whose key it used, what it found and what it cost.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "toolbox_runs")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    /// The tool, such as `example.email-find`.
    pub(crate) tool: String,
    /// The job it did.
    pub(crate) job: Option<String>,
    /// The service it called.
    pub(crate) service: String,
    /// Whose key: `none` or `own`.
    pub(crate) key: String,
    /// Who started it, such as `person:<id>` or `key:<id>`.
    pub(crate) started_by: String,
    /// `working`, `found`, `nothing` or `failed`.
    pub(crate) state: String,
    pub(crate) input: Json,
    /// The normal answer of the job: one result or the list of them.
    pub(crate) result: Option<Json>,
    /// How many rows the page has, for a list.
    pub(crate) rows: Option<i64>,
    /// How many there are in all, where the service says so.
    pub(crate) total: Option<Json>,
    /// Where the next page starts.
    pub(crate) next: Option<Json>,
    /// What the service sent, kept only for a run with the workspace's own key.
    pub(crate) raw: Option<Json>,
    pub(crate) cost_usd: Option<f64>,
    /// The amounts the service counted, as a list of `{ amount, unit }`, and the money it took in its own currency when
    /// that is not US dollars, with the code of the currency as the unit, such as `EUR`.
    pub(crate) cost: Json,
    pub(crate) calls: i32,
    /// The work the service goes on with, for long work.
    pub(crate) work: Option<String>,
    pub(crate) error_code: Option<String>,
    /// What a person reads about the failure.
    pub(crate) error: Option<String>,
    /// Whether its results are about persons.
    pub(crate) personal: bool,
    pub(crate) started_at: OffsetDateTime,
    pub(crate) finished_at: Option<OffsetDateTime>,
    /// When it is erased.
    pub(crate) keep_until: OffsetDateTime,
    /// The tools a run of a job left behind before this one, each with why: a list of [`Try`].
    pub(crate) tried: Json,
    /// The tools a run of a job still asks after a miss, in order.
    pub(crate) next_tools: Json,
    /// The fields of the input that the tool does not take.
    pub(crate) left_out: Json,
    /// The fields of the answer that the module which asked for it does not want: they are dropped before the answer is
    /// written, and what the service sent is not kept.
    pub(crate) not_kept: Json,
    /// The most the run may cost in all, in US dollars.
    pub(crate) most_usd: Option<f64>,
    /// What the run may still cost, in US dollars: held against the budgets until it ends, and kept when whether the
    /// service did the work is not known.
    pub(crate) held_usd: Option<f64>,
    /// What the module that asked for it calls the run. One that a person started has none, nor the next two.
    pub(crate) request_key: Option<String>,
    /// The project it is for. Only the module that asked for it shows it, in that project.
    pub(crate) project_id: Option<Uuid>,
    /// The record it was run for, as `{ module, kind, id }`.
    pub(crate) what_for: Option<Json>,
    /// How often the run was written after its start, so that nobody writes over what somebody else wrote meanwhile.
    pub(crate) writes: i32,
    /// Whether a call is out whose answer is not written yet. When the run stops then, nobody knows what it cost.
    pub(crate) is_asking: bool,
    /// When its last call was made. What the run cost and holds counts for the day and the month of this moment.
    pub(crate) asked_at: Option<OffsetDateTime>,
    /// Until when the service may go on with its work, for long work.
    pub(crate) work_until: Option<OffsetDateTime>,
    /// Whether the person it is run for is erased. The run goes on, because it is paid for, and ends without its answer.
    pub(crate) person_gone: bool,
}

impl ActiveModelBehavior for ActiveModel {}

/// A tool a run of a job left behind, and why.
#[derive(
    Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "camelCase")]
#[schema(as = ToolboxTry)]
pub(crate) struct Try {
    /// The tool.
    pub(crate) tool: String,
    /// `nothing`, `failed`, or `skipped` when it was not asked.
    pub(crate) state: String,
    /// The code of the failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) code: Option<String>,
    /// Why it was left, for a person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) reason: Option<String>,
    /// What it cost, in US dollars.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) cost_usd: Option<f64>,
    /// The calls it made.
    #[serde(default)]
    pub(crate) calls: i32,
}
