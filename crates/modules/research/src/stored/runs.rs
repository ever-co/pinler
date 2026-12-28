// SPDX-License-Identifier: Apache-2.0
//! Stored runs as other modules hold them.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_research_data_api::{
    CompletedRunsAsked, ProjectId, Run, RunId, RunOrder, RunStatus, ScheduleId,
};
use sea_orm::{
    ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _, QuerySelect as _,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::tables::run::{self, Status};

/// The newest completed runs of some operations.
pub(super) async fn completed(
    txn: &TenantTxn,
    asked: &CompletedRunsAsked,
) -> Result<Vec<run::Model>, DbErr> {
    use run::Column as R;
    let newest = match asked.order {
        RunOrder::Completion => R::CompletedAt,
        RunOrder::Creation => R::CreatedAt,
    };
    run::Entity::find()
        .filter(R::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(R::ProjectId.eq(asked.project.0))
        .filter(R::Status.eq(Status::Completed))
        .filter(R::Capability.is_in(asked.capabilities.iter().map(String::as_str)))
        .order_by_desc(newest)
        .order_by_desc(R::Id)
        .limit(u64::from(asked.limit))
        .all(txn.conn())
        .await
}

pub(crate) const fn status_of(status: Status) -> RunStatus {
    match status {
        Status::Queued => RunStatus::Queued,
        Status::Running => RunStatus::Running,
        Status::Completed => RunStatus::Completed,
        Status::Failed => RunStatus::Failed,
    }
}

/// A stored value in the form of the contract. A run stored in another form is an error of the log, because nobody may
/// take it for a run that found nothing.
pub(crate) fn read<T: DeserializeOwned>(run: uuid::Uuid, stored: Value) -> Answer<T> {
    serde_json::from_value(stored)
        .map_err(|error| CallError::permanent("stored_form", format!("run {run}: {error}")))
}

pub(crate) fn view(row: run::Model) -> Answer<Run> {
    let id = row.id;
    Ok(Run {
        id: RunId(id),
        project: ProjectId(row.project_id),
        provider: row.provider_id,
        capability: row.capability,
        input: read(id, row.input)?,
        series: row.series,
        status: status_of(row.status),
        schedule: row.schedule_id.map(ScheduleId),
        error: row.error,
        observations: read(id, row.observations)?,
        recommendations: read(id, row.recommendations)?,
        cost: row.cost.map(|cost| read(id, cost)).transpose()?,
        created_at: row.created_at,
        started_at: row.started_at,
        completed_at: row.completed_at,
    })
}
