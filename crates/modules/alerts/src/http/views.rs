// SPDX-License-Identifier: Apache-2.0
//! What the operations answer, with the names of the old API: `trigger` for the kind, `sinkId` for the channel and
//! `baselineRunId` for the earlier run.

use std::collections::HashMap;

use ever_pinler_research_api::{RunHeader, RunId};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::tables::{Delivery, entry, rule};

/// The name of the schema of a kind; the router puts the kinds of the build in its place.
pub(crate) const TRIGGER: &str = "AlertTrigger";

/// A kind of alert of this build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize, ToSchema)]
#[serde(transparent)]
#[schema(as = AlertTrigger)]
pub(crate) struct AlertTrigger(pub(crate) String);

/// A rule of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AlertRule)]
pub(crate) struct AlertRuleView {
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) trigger: AlertTrigger,
    pub(crate) sink_id: String,
    pub(crate) enabled: bool,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) created_at: OffsetDateTime,
}

impl From<rule::Model> for AlertRuleView {
    fn from(row: rule::Model) -> Self {
        Self {
            id: row.id,
            project_id: row.project_id,
            trigger: AlertTrigger(row.kind),
            sink_id: row.channel,
            enabled: row.enabled,
            created_at: row.created_at,
        }
    }
}

/// An alert of a project, with where its delivery stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ResearchAlert)]
pub(crate) struct ResearchAlertView {
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) rule_id: Uuid,
    /// Open the project run endpoint for the triggering check. Null when no run raised the alert.
    #[schema(required = true)]
    pub(crate) run_id: Option<Uuid>,
    #[schema(required = true)]
    pub(crate) baseline_run_id: Option<Uuid>,
    /// The supplier of the run. Null when no run raised the alert, or its run is gone.
    #[schema(required = true)]
    pub(crate) provider_id: Option<String>,
    /// The operation of the run. Null when no run raised the alert, or its run is gone.
    #[schema(required = true)]
    pub(crate) capability: Option<String>,
    #[schema(required = true)]
    pub(crate) schedule_id: Option<Uuid>,
    pub(crate) trigger: AlertTrigger,
    pub(crate) sink_id: String,
    #[schema(required = true, minimum = 1)]
    pub(crate) previous_position: Option<i32>,
    #[schema(required = true, minimum = 1)]
    pub(crate) current_position: Option<i32>,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) observed_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    pub(crate) read_at: Option<OffsetDateTime>,
    #[schema(inline)]
    pub(crate) delivery: Delivery,
    #[schema(minimum = 0)]
    pub(crate) attempts: i32,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    pub(crate) delivered_at: Option<OffsetDateTime>,
    /// What it says beyond its headline, a line each.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schema(required = false)]
    pub(crate) details: Vec<String>,
}

impl ResearchAlertView {
    /// An alert with what `research` says about its run, when it knows it.
    pub(crate) fn of(row: entry::Model, runs: &HashMap<RunId, RunHeader>) -> Self {
        let run = row.run_id.and_then(|id| runs.get(&RunId(id)));
        Self {
            id: row.id,
            project_id: row.project_id,
            rule_id: row.rule_id,
            run_id: row.run_id,
            baseline_run_id: row.earlier_run_id,
            provider_id: run.map(|run| run.provider.clone()),
            capability: run.map(|run| run.capability.clone()),
            schedule_id: run
                .and_then(|run| run.schedule)
                .map(ever_pinler_research_api::ScheduleId::uuid),
            trigger: AlertTrigger(row.kind),
            sink_id: row.channel,
            previous_position: row.previous_position,
            current_position: row.current_position,
            observed_at: row.observed_at,
            created_at: row.created_at,
            read_at: row.read_at,
            delivery: row.delivery,
            attempts: row.attempts,
            delivered_at: row.delivered_at,
            details: row.details.unwrap_or_default(),
        }
    }
}

/// An alert that was read, and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AlertRead)]
pub(crate) struct AlertReadView {
    pub(crate) id: Uuid,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) read_at: OffsetDateTime,
}

/// The alert an operation was about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = AlertIdentifier)]
pub(crate) struct AlertIdentifier {
    pub(crate) id: Uuid,
}
