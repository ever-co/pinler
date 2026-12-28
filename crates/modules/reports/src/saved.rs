// SPDX-License-Identifier: Apache-2.0
//! The saved views as they are stored.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use sea_orm::{QueryOrder as _, QuerySelect as _};
use serde_json::Value;
use time::OffsetDateTime;

use crate::reading::Page;
use crate::tables::view::{self, Column, Entity, Report};

/// Stores a view. False when the project has one with its request key already.
pub(crate) async fn insert(txn: &TenantTxn, view: view::Model) -> Result<bool, DbErr> {
    let once = OnConflict::columns([Column::WorkspaceId, Column::ProjectId, Column::RequestKey])
        .do_nothing()
        .to_owned();
    let written = Entity::insert(view::ActiveModel::from(view).reset_all())
        .on_conflict(once)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(written == 1)
}

fn of_project(txn: &TenantTxn, project: Uuid) -> Select<Entity> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
}

pub(crate) async fn find(
    txn: &TenantTxn,
    project: Uuid,
    id: Uuid,
) -> Result<Option<view::Model>, DbErr> {
    let asked = of_project(txn, project).filter(Column::Id.eq(id));
    asked.one(txn.conn()).await
}

/// The view a request with this key made.
pub(crate) async fn made_by(
    txn: &TenantTxn,
    project: Uuid,
    key: &str,
) -> Result<Option<view::Model>, DbErr> {
    let asked = of_project(txn, project).filter(Column::RequestKey.eq(key));
    asked.one(txn.conn()).await
}

/// The active or the archived views, the last changed first, and one more than the page holds when there are more.
pub(crate) async fn page(
    txn: &TenantTxn,
    project: Uuid,
    is_archived: bool,
    page: Page,
) -> Result<Vec<view::Model>, DbErr> {
    let kept = if is_archived {
        Column::ArchivedAt.is_not_null()
    } else {
        Column::ArchivedAt.is_null()
    };
    of_project(txn, project)
        .filter(kept)
        .order_by_desc(Column::UpdatedAt)
        .order_by_desc(Column::Id)
        .limit(page.limit + 1)
        .offset(page.offset)
        .all(txn.conn())
        .await
}

/// What a change leaves of a view.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Changed {
    pub(crate) name: String,
    pub(crate) report: Report,
    pub(crate) filters: Value,
    pub(crate) archived_at: Option<OffsetDateTime>,
    pub(crate) at: OffsetDateTime,
}

/// Writes a change of a view as it was read. Nothing when somebody changed the view meanwhile.
pub(crate) async fn change(
    txn: &TenantTxn,
    read: &view::Model,
    to: Changed,
) -> Result<Option<view::Model>, DbErr> {
    let new = view::Model {
        name: to.name,
        report: to.report,
        filters: to.filters,
        revision: read.revision + 1,
        archived_at: to.archived_at,
        updated_at: to.at,
        ..read.clone()
    };
    let written = Entity::update_many()
        .set(view::ActiveModel::from(new.clone()).reset_all())
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::Id.eq(read.id))
        .filter(Column::Revision.eq(read.revision))
        .exec(txn.conn())
        .await?;
    Ok((written.rows_affected == 1).then_some(new))
}
