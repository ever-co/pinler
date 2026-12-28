// SPDX-License-Identifier: Apache-2.0
//! The stored questions of a project. A save names the revision it was opened at, and the row is written only while it
//! still has that revision, so of two saves at once one is told that the list changed.

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::sea_query::{Expr, OnConflict};
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _};
use time::OffsetDateTime;

use crate::tables::question_set;

/// The questions and competitors a person saves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Kept {
    pub(crate) questions: Vec<String>,
    pub(crate) competitors: Vec<String>,
}

/// What a save did.
#[derive(Debug)]
pub(crate) enum Saved {
    /// The list was saved, with the questions it no longer holds.
    Changed {
        row: question_set::Model,
        removed: Vec<String>,
    },
    /// The list is what it was.
    Same(question_set::Model),
    /// Somebody saved the list since it was opened.
    Stale,
}

pub(crate) async fn find(
    txn: &TenantTxn,
    project: ProjectId,
) -> Result<Option<question_set::Model>, DbErr> {
    question_set::Entity::find_by_id(project.uuid())
        .filter(question_set::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .one(txn.conn())
        .await
}

/// The sites a project saved as its competitors.
pub(crate) async fn competitors(txn: &TenantTxn, project: ProjectId) -> Result<Vec<String>, DbErr> {
    let found = find(txn, project).await?;
    Ok(found.map_or_default(|row| row.competitors))
}

/// Saves the list opened at a revision, 0 before the first save.
pub(crate) async fn save(
    txn: &TenantTxn,
    project: ProjectId,
    revision: i32,
    kept: Kept,
    now: OffsetDateTime,
) -> Result<Saved, DbErr> {
    let Some(current) = find(txn, project).await? else {
        return first_save(txn, project, revision, kept, now).await;
    };
    if current.revision != revision {
        return Ok(Saved::Stale);
    }
    let same = current.questions == kept.questions && current.competitors == kept.competitors;
    if same {
        return Ok(Saved::Same(current));
    }
    let row = question_set::ActiveModel {
        revision: Set(revision + 1),
        questions: Set(kept.questions),
        competitors: Set(kept.competitors),
        updated_at: Set(now),
        ..Default::default()
    };
    let changed = question_set::Entity::update_many()
        .set(row)
        .filter(question_set::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(question_set::Column::ProjectId.eq(project.uuid()))
        .filter(question_set::Column::Revision.eq(revision))
        .exec_with_returning(txn.conn())
        .await?;
    let Some(row) = changed.into_iter().next() else {
        return Ok(Saved::Stale);
    };
    let removed = current.questions.into_iter();
    let removed = removed.filter(|question| !row.questions.contains(question));
    Ok(Saved::Changed {
        removed: removed.collect(),
        row,
    })
}

async fn first_save(
    txn: &TenantTxn,
    project: ProjectId,
    revision: i32,
    kept: Kept,
    now: OffsetDateTime,
) -> Result<Saved, DbErr> {
    if revision != 0 {
        return Ok(Saved::Stale);
    }
    let row = question_set::ActiveModel {
        project_id: Set(project.uuid()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        revision: Set(1),
        questions: Set(kept.questions),
        competitors: Set(kept.competitors),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let one_a_project = OnConflict::column(question_set::Column::ProjectId)
        .do_nothing()
        .to_owned();
    let made = question_set::Entity::insert(row)
        .on_conflict(one_a_project)
        .exec_without_returning(txn.conn())
        .await?;
    let row = find(txn, project).await?;
    match row.filter(|_| made > 0) {
        Some(row) => Ok(Saved::Changed {
            row,
            removed: Vec::new(),
        }),
        None => Ok(Saved::Stale),
    }
}

/// Takes the list at a revision for the rest of the transaction, so that a save or another confirm waits for it. False
/// when the list has another revision by now.
pub(crate) async fn hold(
    txn: &TenantTxn,
    project: ProjectId,
    revision: i32,
) -> Result<bool, DbErr> {
    let held = question_set::Entity::update_many()
        .col_expr(
            question_set::Column::Revision,
            Expr::col(question_set::Column::Revision),
        )
        .filter(question_set::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(question_set::Column::ProjectId.eq(project.uuid()))
        .filter(question_set::Column::Revision.eq(revision))
        .exec(txn.conn())
        .await?;
    Ok(held.rows_affected > 0)
}
