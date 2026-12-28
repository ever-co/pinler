// SPDX-License-Identifier: Apache-2.0
//! The rules of a project: one for each kind and channel, kept in step with the list of enabled rules that a task of
//! the server reads for every workspace.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::QueryOrder as _;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use time::OffsetDateTime;

use crate::tables::{enabled, entry, rule};

/// A rule asked for: its project, kind and channel.
pub(crate) struct Wanted<'a> {
    pub(crate) id: Uuid,
    pub(crate) project: Uuid,
    pub(crate) kind: &'a str,
    pub(crate) channel: &'a str,
    pub(crate) now: OffsetDateTime,
}

/// The rule of the project for this kind and channel: the one that exists, paused too, or a new one that is enabled.
/// Two requests at once get the same rule.
pub(crate) async fn create(txn: &TenantTxn, wanted: Wanted<'_>) -> Result<rule::Model, DbErr> {
    let row = rule::ActiveModel {
        id: Set(wanted.id),
        project_id: Set(wanted.project),
        kind: Set(wanted.kind.to_owned()),
        channel: Set(wanted.channel.to_owned()),
        enabled: Set(true),
        workspace_id: Set(txn.scope().workspace().uuid()),
        created_at: Set(wanted.now),
        updated_at: Set(wanted.now),
    };
    let once = OnConflict::columns([
        rule::Column::WorkspaceId,
        rule::Column::ProjectId,
        rule::Column::Kind,
        rule::Column::Channel,
    ])
    .do_nothing()
    .to_owned();
    let added = rule::Entity::insert(row)
        .on_conflict(once)
        .exec_without_returning(txn.conn())
        .await?;
    let found = rule::Entity::find()
        .filter(rule::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(rule::Column::ProjectId.eq(wanted.project))
        .filter(rule::Column::Kind.eq(wanted.kind))
        .filter(rule::Column::Channel.eq(wanted.channel))
        .one(txn.conn())
        .await?;
    let found = found.ok_or_else(|| DbErr::RecordNotFound("the rule just written".to_owned()))?;
    if added > 0 {
        list_as_enabled(txn, &found).await?;
    }
    Ok(found)
}

/// The rules of a project, the newest first.
pub(crate) async fn of_project(txn: &TenantTxn, project: Uuid) -> Result<Vec<rule::Model>, DbErr> {
    rule::Entity::find()
        .filter(rule::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(rule::Column::ProjectId.eq(project))
        .order_by_desc(rule::Column::CreatedAt)
        .order_by_desc(rule::Column::Id)
        .all(txn.conn())
        .await
}

/// One rule of a project.
pub(crate) async fn find(
    txn: &TenantTxn,
    project: Uuid,
    id: Uuid,
) -> Result<Option<rule::Model>, DbErr> {
    rule::Entity::find_by_id(id)
        .filter(rule::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(rule::Column::ProjectId.eq(project))
        .one(txn.conn())
        .await
}

/// The rule an alert came from.
pub(crate) async fn of_alert(
    txn: &TenantTxn,
    alert: &entry::Model,
) -> Result<Option<rule::Model>, DbErr> {
    rule::Entity::find_by_id(alert.rule_id)
        .filter(rule::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .one(txn.conn())
        .await
}

/// The enabled rules of a project for one kind, the oldest first.
pub(crate) async fn enabled_for(
    txn: &TenantTxn,
    project: Uuid,
    kind: &str,
) -> Result<Vec<rule::Model>, DbErr> {
    rule::Entity::find()
        .filter(rule::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(rule::Column::ProjectId.eq(project))
        .filter(rule::Column::Kind.eq(kind))
        .filter(rule::Column::Enabled.eq(true))
        .order_by_asc(rule::Column::CreatedAt)
        .order_by_asc(rule::Column::Id)
        .all(txn.conn())
        .await
}

/// Enables or pauses a rule, and keeps the list of enabled rules in step.
pub(crate) async fn set_enabled(
    txn: &TenantTxn,
    found: rule::Model,
    enabled: bool,
    now: OffsetDateTime,
) -> Result<rule::Model, DbErr> {
    if found.enabled == enabled {
        return Ok(found);
    }
    let mut row: rule::ActiveModel = found.into();
    row.enabled = Set(enabled);
    row.updated_at = Set(now);
    let saved = rule::Entity::update(row)
        .validate()?
        .filter(rule::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .exec(txn.conn())
        .await?;
    if enabled {
        list_as_enabled(txn, &saved).await?;
    } else {
        enabled::Entity::delete_by_id(saved.id)
            .exec(txn.conn())
            .await?;
    }
    Ok(saved)
}

async fn list_as_enabled(txn: &TenantTxn, saved: &rule::Model) -> Result<(), DbErr> {
    let row = enabled::ActiveModel {
        id: Set(saved.id),
        kind: Set(saved.kind.clone()),
        project_id: Set(saved.project_id),
        workspace_id: Set(saved.workspace_id),
        created_at: Set(saved.updated_at),
    };
    let insert = enabled::Entity::insert(row).on_conflict_do_nothing();
    insert.exec_without_returning(txn.conn()).await.map(drop)
}
