// SPDX-License-Identifier: Apache-2.0
//! The watchlist as it is stored. A check saved from a finding has an id made of its source, so saving it again, or at
//! the same moment twice, keeps one row.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::sea_query::OnConflict;
use sea_orm::{
    ActiveValue, ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _,
    QuerySelect as _,
};
use serde_json::{Map, Value};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::tables::watch::{self, Column, Entity};

/// A check to keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewWatch {
    pub(crate) id: Uuid,
    pub(crate) project: Uuid,
    pub(crate) name: String,
    pub(crate) kind: String,
    pub(crate) provider: String,
    pub(crate) capability: String,
    pub(crate) input: Map<String, Value>,
    /// The run and the place of the finding it was saved from.
    pub(crate) source: Option<(Uuid, i32)>,
    pub(crate) at: OffsetDateTime,
}

fn row_of(workspace: Uuid, new: NewWatch) -> watch::ActiveModel {
    watch::ActiveModel {
        workspace_id: ActiveValue::Set(workspace),
        id: ActiveValue::Set(new.id),
        project_id: ActiveValue::Set(new.project),
        name: ActiveValue::Set(new.name),
        kind: ActiveValue::Set(new.kind),
        provider_id: ActiveValue::Set(new.provider),
        capability: ActiveValue::Set(new.capability),
        input: ActiveValue::Set(Value::Object(new.input)),
        source_run_id: ActiveValue::Set(new.source.map(|(run, _)| run)),
        source_observation: ActiveValue::Set(new.source.map(|(_, place)| place)),
        created_at: ActiveValue::Set(new.at),
    }
}

/// A check with an id that is taken is not written.
fn once() -> OnConflict {
    OnConflict::columns([Column::WorkspaceId, Column::Id])
        .do_nothing()
        .to_owned()
}

/// Keeps a check, or finds the one with its id.
pub(crate) async fn keep(
    txn: &TenantTxn,
    workspace: Uuid,
    new: NewWatch,
) -> Result<watch::Model, DbErr> {
    let (id, project) = (new.id, new.project);
    Entity::insert(row_of(workspace, new))
        .on_conflict(once())
        .exec_without_returning(txn.conn())
        .await?;
    let kept = find(txn, project, id).await?;
    kept.ok_or_else(|| DbErr::RecordNotFound("a check of another project has its id".to_owned()))
}

/// Keeps those of these checks that are not there yet, and says how many that were. A check a person changed stays as
/// it is.
pub(crate) async fn keep_missing(
    txn: &TenantTxn,
    workspace: Uuid,
    checks: Vec<NewWatch>,
) -> Result<u64, DbErr> {
    let rows = checks.into_iter().map(|new| row_of(workspace, new));
    Entity::insert_many(rows)
        .on_conflict(once())
        .exec_without_returning(txn.conn())
        .await
}

/// Those of these checks a project has, in no order.
pub(crate) async fn among(
    txn: &TenantTxn,
    project: Uuid,
    ids: Vec<Uuid>,
) -> Result<Vec<watch::Model>, DbErr> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
        .filter(Column::Id.is_in(ids))
        .all(txn.conn())
        .await
}

/// A check of a project.
pub(crate) async fn find(
    txn: &TenantTxn,
    project: Uuid,
    id: Uuid,
) -> Result<Option<watch::Model>, DbErr> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
        .filter(Column::Id.eq(id))
        .one(txn.conn())
        .await
}

/// A page of the checks of a project, the newest first.
pub(crate) async fn page(
    txn: &TenantTxn,
    project: Uuid,
    (limit, offset): (u64, u64),
) -> Result<Vec<watch::Model>, DbErr> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
        .order_by_desc(Column::CreatedAt)
        .order_by_desc(Column::Id)
        .limit(limit)
        .offset(offset)
        .all(txn.conn())
        .await
}
