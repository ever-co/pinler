// SPDX-License-Identifier: Apache-2.0
//! The runs as they are stored: a run is written queued, claimed by its job, and ends completed with its findings or
//! failed with a sentence. A state only moves forward, so a late answer never overwrites an end.

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_research_provider_api::RunResult;
use sea_orm::sea_query::{Expr, OnConflict};
use sea_orm::{
    ActiveModelTrait as _, ActiveValue, ColumnTrait as _, EntityTrait as _, QueryFilter as _,
    QueryOrder as _, QuerySelect as _,
};
use serde_json::{Map, Value};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::tables::run::{self, Column, Entity, Status};

/// How many earlier runs of a series an estimate reads the cost of.
const COST_SAMPLES: u64 = 20;

/// A run to store.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NewRun {
    pub(crate) id: Uuid,
    pub(crate) project: Uuid,
    pub(crate) schedule: Option<Uuid>,
    pub(crate) request_key: Option<String>,
    pub(crate) provider: String,
    pub(crate) capability: String,
    pub(crate) input: Map<String, Value>,
    pub(crate) series: String,
    pub(crate) at: OffsetDateTime,
}

/// Stores a queued run. False when the project has a run with its request key already.
pub(crate) async fn insert(txn: &TenantTxn, workspace: Uuid, new: NewRun) -> Result<bool, DbErr> {
    let row = run::ActiveModel {
        workspace_id: ActiveValue::Set(workspace),
        id: ActiveValue::Set(new.id),
        project_id: ActiveValue::Set(new.project),
        schedule_id: ActiveValue::Set(new.schedule),
        request_key: ActiveValue::Set(new.request_key),
        provider_id: ActiveValue::Set(new.provider),
        capability: ActiveValue::Set(new.capability),
        input: ActiveValue::Set(Value::Object(new.input)),
        series: ActiveValue::Set(new.series),
        status: ActiveValue::Set(Status::Queued),
        error: ActiveValue::Set(None),
        observations: ActiveValue::Set(Value::Array(Vec::new())),
        recommendations: ActiveValue::Set(Value::Array(Vec::new())),
        cost: ActiveValue::Set(None),
        created_at: ActiveValue::Set(new.at),
        started_at: ActiveValue::Set(None),
        completed_at: ActiveValue::Set(None),
        figures: ActiveValue::Set(0),
        answers_order: ActiveValue::Set(None),
    };
    let once = OnConflict::columns([Column::WorkspaceId, Column::ProjectId, Column::RequestKey])
        .do_nothing()
        .to_owned();
    let written = Entity::insert(row)
        .on_conflict(once)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(written == 1)
}

/// Stores a run as it is. False when the workspace has a run with its id already.
pub(crate) async fn insert_once(txn: &TenantTxn, row: run::Model) -> Result<bool, DbErr> {
    let once = OnConflict::columns([Column::WorkspaceId, Column::Id])
        .do_nothing()
        .to_owned();
    let written = Entity::insert(run::ActiveModel::from(row).reset_all())
        .on_conflict(once)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(written == 1)
}

/// The run of a project with this request key.
pub(crate) async fn by_key(
    txn: &TenantTxn,
    project: Uuid,
    key: &str,
) -> Result<Option<run::Model>, DbErr> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
        .filter(Column::RequestKey.eq(key))
        .one(txn.conn())
        .await
}

/// A run of a project.
pub(crate) async fn find(
    txn: &TenantTxn,
    project: Uuid,
    id: Uuid,
) -> Result<Option<run::Model>, DbErr> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
        .filter(Column::Id.eq(id))
        .one(txn.conn())
        .await
}

/// A run of the workspace, whatever its project.
pub(crate) async fn by_id(txn: &TenantTxn, id: Uuid) -> Result<Option<run::Model>, DbErr> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::Id.eq(id))
        .one(txn.conn())
        .await
}

/// The runs of a project with these ids, in no order.
pub(crate) async fn with_ids(
    txn: &TenantTxn,
    project: Uuid,
    ids: Vec<Uuid>,
) -> Result<Vec<run::Model>, DbErr> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
        .filter(Column::Id.is_in(ids))
        .all(txn.conn())
        .await
}

/// Which runs of a project a page holds: of one series, in one state, of one supplier, each when named.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Filters<'a> {
    pub(crate) series: Option<&'a str>,
    pub(crate) status: Option<Status>,
    pub(crate) provider: Option<&'a str>,
}

/// A page of the runs of a project that hold to the filters, the newest first.
pub(crate) async fn page(
    txn: &TenantTxn,
    project: Uuid,
    filters: Filters<'_>,
    (limit, offset): (u64, u64),
) -> Result<Vec<run::Model>, DbErr> {
    let mut rows = Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project));
    if let Some(series) = filters.series {
        rows = rows.filter(Column::Series.eq(series));
    }
    if let Some(status) = filters.status {
        rows = rows.filter(Column::Status.eq(status));
    }
    if let Some(provider) = filters.provider {
        rows = rows.filter(Column::ProviderId.eq(provider));
    }
    rows.order_by_desc(Column::CreatedAt)
        .order_by_desc(Column::Id)
        .limit(limit)
        .offset(offset)
        .all(txn.conn())
        .await
}

/// The costs of the newest completed runs of a series that name one.
pub(crate) async fn recent_costs(
    txn: &TenantTxn,
    project: Uuid,
    series: &str,
) -> Result<Vec<Value>, DbErr> {
    let rows = Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
        .filter(Column::Series.eq(series))
        .filter(Column::Status.eq(Status::Completed))
        .filter(Column::Cost.is_not_null())
        .order_by_desc(Column::CompletedAt)
        .order_by_desc(Column::Id)
        .limit(COST_SAMPLES)
        .all(txn.conn())
        .await?;
    Ok(rows.into_iter().filter_map(|row| row.cost).collect())
}

/// Moves a queued run to running. False when it is not queued any more.
pub(crate) async fn claim(txn: &TenantTxn, id: Uuid, at: OffsetDateTime) -> Result<bool, DbErr> {
    let claimed = Entity::update_many()
        .col_expr(Column::Status, Expr::value(Status::Running))
        .col_expr(Column::StartedAt, Expr::value(at))
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::Id.eq(id))
        .filter(Column::Status.eq(Status::Queued))
        .exec(txn.conn())
        .await?;
    Ok(claimed.rows_affected == 1)
}

/// Keeps what a running run found. False when it is not running any more.
pub(crate) async fn complete(
    txn: &TenantTxn,
    id: Uuid,
    result: &RunResult,
    at: OffsetDateTime,
) -> Result<bool, DbErr> {
    let as_json = |value: Result<Value, serde_json::Error>| {
        value.map_err(|error| DbErr::Custom(format!("a result that is no JSON: {error}")))
    };
    let observations = as_json(serde_json::to_value(&result.observations))?;
    let recommendations = as_json(serde_json::to_value(&result.recommendations))?;
    let cost = result.cost.as_ref().map(serde_json::to_value).transpose();
    let cost = as_json(cost.map(|cost| cost.unwrap_or(Value::Null)))?;
    let cost = (!cost.is_null()).then_some(cost);
    let completed = Entity::update_many()
        .col_expr(Column::Status, Expr::value(Status::Completed))
        .col_expr(Column::Observations, Expr::value(observations))
        .col_expr(Column::Recommendations, Expr::value(recommendations))
        .col_expr(Column::Cost, Expr::value(cost))
        .col_expr(Column::CompletedAt, Expr::value(at))
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::Id.eq(id))
        .filter(Column::Status.eq(Status::Running))
        .exec(txn.conn())
        .await?;
    Ok(completed.rows_affected == 1)
}

/// Ends a run that has not ended with a sentence. False when it had ended.
pub(crate) async fn fail(
    txn: &TenantTxn,
    id: Uuid,
    sentence: &str,
    at: OffsetDateTime,
) -> Result<bool, DbErr> {
    let open = [Status::Queued, Status::Running];
    let failed = Entity::update_many()
        .col_expr(Column::Status, Expr::value(Status::Failed))
        .col_expr(Column::Error, Expr::value(sentence))
        .col_expr(Column::CompletedAt, Expr::value(at))
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::Id.eq(id))
        .filter(Column::Status.is_in(open))
        .exec(txn.conn())
        .await?;
    Ok(failed.rows_affected == 1)
}
