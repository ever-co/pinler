// SPDX-License-Identifier: Apache-2.0
//! What Pinler observed itself, kept as a completed run that an alert can name, and what alerts read of runs.

use ever_pinler_core::contract::CallError;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::Project;
use ever_pinler_research_api::{
    Finish, PINLER, ProjectId, RankEvidence, RecordRun, RunFinished, RunHeader, RunId, ScheduleId,
};
use sea_orm::{
    ColumnTrait as _, EntityTrait as _, FromQueryResult, QueryFilter as _, QueryOrder as _,
    QuerySelect as _, Select,
};
use serde::Serialize;
use serde_json::Value;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::actions;
use crate::figures::{self, sha256_of};
use crate::runs;
use crate::service::Done;
use crate::stored::runs::{read, status_of};
use crate::tables::run::{self, Column, Entity, Status};

/// Two runs with one key are compared with each other. The history of a series takes only a SHA-256, so the key becomes
/// one, as the old app made it.
fn series_of(key: &str) -> String {
    sha256_of(&format!("pinler:{key}"))
}

fn json(value: &impl Serialize) -> Done<Value> {
    let written = serde_json::to_value(value);
    Ok(written.map_err(|error| CallError::permanent("invalid_record", error.to_string()))?)
}

/// Keeps a record with its actions and the rows of its figures, and says that it completed. One that is there already
/// changes nothing.
pub(super) async fn keep(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: &Project,
    record: RecordRun,
) -> Done<()> {
    let row = run::Model {
        workspace_id: txn.scope().workspace().0,
        id: record.id.0,
        project_id: project.id.0,
        schedule_id: None,
        request_key: None,
        provider_id: PINLER.to_owned(),
        capability: record.capability.clone(),
        input: Value::Object(record.input),
        series: series_of(&record.series_key),
        status: Status::Completed,
        error: None,
        observations: json(&record.observations)?,
        recommendations: json(&record.recommendations)?,
        cost: None,
        created_at: record.at,
        started_at: Some(record.at),
        completed_at: Some(record.at),
        figures: 0,
        answers_order: None,
    };
    if !runs::insert_once(txn, row.clone()).await? {
        return Ok(());
    }
    actions::add(cx, txn, &row, &record.recommendations, record.at).await?;
    figures::keep(cx, txn, &project.domain, &[row]).await?;
    let event = RunFinished {
        run_id: record.id,
        project_id: record.project,
        status: Finish::Completed,
        capability: record.capability,
        completed_at: record.at,
        trigger: record.trigger,
    };
    cx.events().emit(txn, &event).await?;
    Ok(())
}

/// The columns of a run that say what it is, without what it found.
#[derive(Debug, Clone, FromQueryResult)]
pub(super) struct HeaderRow {
    id: Uuid,
    project_id: Uuid,
    provider_id: String,
    capability: String,
    schedule_id: Option<Uuid>,
    status: Status,
    series: String,
    created_at: OffsetDateTime,
    completed_at: Option<OffsetDateTime>,
}

impl From<HeaderRow> for RunHeader {
    fn from(row: HeaderRow) -> Self {
        Self {
            id: RunId(row.id),
            project: ProjectId(row.project_id),
            provider: row.provider_id,
            capability: row.capability,
            schedule: row.schedule_id.map(ScheduleId),
            status: status_of(row.status),
            series: row.series,
            created_at: row.created_at,
            completed_at: row.completed_at,
        }
    }
}

fn headers(runs: Select<Entity>) -> Select<Entity> {
    runs.select_only().columns([
        Column::Id,
        Column::ProjectId,
        Column::ProviderId,
        Column::Capability,
        Column::ScheduleId,
        Column::Status,
        Column::Series,
        Column::CreatedAt,
        Column::CompletedAt,
    ])
}

/// The runs of the workspace with these ids, in the order asked and each once.
pub(super) async fn with_ids(txn: &TenantTxn, ids: &[RunId]) -> Result<Vec<RunHeader>, DbErr> {
    let named = Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::Id.is_in(ids.iter().map(|id| id.0)));
    let found: Vec<HeaderRow> = headers(named).into_model().all(txn.conn()).await?;
    let mut found: Vec<RunHeader> = found.into_iter().map(Into::into).collect();
    let place = |run: &RunHeader| ids.iter().position(|id| *id == run.id);
    found.sort_by_key(place);
    Ok(found)
}

/// The newest completed run of a series that completed before a moment.
pub(super) async fn previous(
    txn: &TenantTxn,
    project: Uuid,
    series: &str,
    before: OffsetDateTime,
) -> Result<Option<RunHeader>, DbErr> {
    let earlier = completed(txn, project)
        .filter(Column::Series.eq(series))
        .filter(Column::CompletedAt.lt(before));
    let newest: Option<HeaderRow> = headers(earlier).into_model().one(txn.conn()).await?;
    Ok(newest.map(Into::into))
}

/// The newest completed run of an operation.
pub(super) async fn newest(
    txn: &TenantTxn,
    project: Uuid,
    capability: &str,
) -> Result<Option<run::Model>, DbErr> {
    let runs = completed(txn, project).filter(Column::Capability.eq(capability));
    runs.one(txn.conn()).await
}

/// The completed runs of a project, the newest first.
fn completed(txn: &TenantTxn, project: Uuid) -> Select<Entity> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
        .filter(Column::Status.eq(Status::Completed))
        .order_by_desc(Column::CompletedAt)
        .order_by_desc(Column::Id)
        .limit(1)
}

/// The rank findings of a run.
pub(super) fn ranks_of(row: run::Model) -> Done<RankEvidence> {
    let findings: Vec<_> = read(row.id, row.observations)?;
    Ok(RankEvidence::of(RunId(row.id), &findings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_series_of_a_record_is_the_one_the_old_app_made() {
        // node -e "crypto.createHash('sha256').update('pinler:thread:1').digest('hex')"
        let old = "eff0b348e9f13e5d5bcd57db2b52b679a39267f492668634b0654db4cd5da1bd";
        assert_eq!(series_of("thread:1"), old);
    }
}
