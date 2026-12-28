// SPDX-License-Identifier: Apache-2.0
//! What the owner of a project was told of its figures and still holds, so each thing is told once.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::PaginatorTrait as _;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, OnConflict};
use time::{Date, OffsetDateTime};

use crate::domain::caps::day_of;
use crate::tables::kinds::NoticeKind;
use crate::tables::setup::notice;

/// What was told of one kind and still holds: a company, or prompts.
pub(crate) async fn told(
    txn: &TenantTxn,
    project: Uuid,
    kind: NoticeKind,
) -> Result<BTreeSet<Uuid>, DbErr> {
    let rows = notice::Entity::find()
        .filter(notice::Column::ProjectId.eq(project))
        .filter(notice::Column::Kind.eq(kind))
        .all(txn.conn())
        .await?;
    Ok(rows.into_iter().map(|row| row.subject_id).collect())
}

/// What was told of one kind and is not over, each with the last day it held.
pub(crate) async fn last_held(
    txn: &TenantTxn,
    project: Uuid,
    kind: NoticeKind,
) -> Result<BTreeMap<Uuid, Date>, DbErr> {
    let rows = notice::Entity::find()
        .filter(notice::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(notice::Column::ProjectId.eq(project))
        .filter(notice::Column::Kind.eq(kind))
        .all(txn.conn())
        .await?;
    let held = rows
        .into_iter()
        .map(|row| (row.subject_id, day_of(row.updated_at)));
    Ok(held.collect())
}

/// Remembers that these were told and hold today too.
pub(crate) async fn still_hold(
    txn: &TenantTxn,
    project: Uuid,
    kind: NoticeKind,
    subjects: &BTreeSet<Uuid>,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    if subjects.is_empty() {
        return Ok(());
    }
    notice::Entity::update_many()
        .col_expr(notice::Column::UpdatedAt, Expr::value(now))
        .filter(notice::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(notice::Column::ProjectId.eq(project))
        .filter(notice::Column::Kind.eq(kind))
        .filter(notice::Column::SubjectId.is_in(subjects.iter().copied()))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// How many of one kind were told from a time on and before another, and still hold.
pub(crate) async fn told_within(
    txn: &TenantTxn,
    project: Uuid,
    kind: NoticeKind,
    times: Range<OffsetDateTime>,
) -> Result<u64, DbErr> {
    notice::Entity::find()
        .filter(notice::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(notice::Column::ProjectId.eq(project))
        .filter(notice::Column::Kind.eq(kind))
        .filter(notice::Column::CreatedAt.gte(times.start))
        .filter(notice::Column::CreatedAt.lt(times.end))
        .count(txn.conn())
        .await
}

/// Remembers what is told now.
pub(crate) async fn remember(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    project: Uuid,
    kind: NoticeKind,
    subjects: &BTreeSet<Uuid>,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    if subjects.is_empty() {
        return Ok(());
    }
    let rows = subjects.iter().map(|subject| notice::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(project),
        kind: Set(kind),
        subject_id: Set(*subject),
        created_at: Set(now),
        updated_at: Set(now),
    });
    let once = OnConflict::columns([
        notice::Column::WorkspaceId,
        notice::Column::ProjectId,
        notice::Column::Kind,
        notice::Column::SubjectId,
    ])
    .do_nothing()
    .to_owned();
    notice::Entity::insert_many(rows)
        .on_conflict(once)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

/// Forgets what no longer holds.
pub(crate) async fn forget(
    txn: &TenantTxn,
    project: Uuid,
    kind: NoticeKind,
    subjects: &BTreeSet<Uuid>,
) -> Result<(), DbErr> {
    if subjects.is_empty() {
        return Ok(());
    }
    notice::Entity::delete_many()
        .filter(notice::Column::ProjectId.eq(project))
        .filter(notice::Column::Kind.eq(kind))
        .filter(notice::Column::SubjectId.is_in(subjects.iter().copied()))
        .exec(txn.conn())
        .await?;
    Ok(())
}
