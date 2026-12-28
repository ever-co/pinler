// SPDX-License-Identifier: Apache-2.0
//! Every query of this module on the proofs that a site belongs to a workspace.

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_db::{DbErr, TenantTxn, Txn};
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, Func};
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _};
use time::{Duration, OffsetDateTime};

use crate::tables::ownership::Method;
use crate::tables::{index, ownership, problem};

/// A site is looked at once in so much time. Whoever asks more often would only ask somebody else's server for more.
const BETWEEN_LOOKS: Duration = Duration::MINUTE;
/// A proof is looked at again after this time, without anybody asking.
const NEXT_LOOK: Duration = Duration::WEEK;
/// The same when nobody could look, or the next look has begun and may not come to its end.
pub(crate) const SOONER: Duration = Duration::DAY;
/// How many proofs one turn of the server begins to look at.
const IN_ONE_TURN: u64 = 500;

/// What is kept about the proof of one site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Kept {
    pub(crate) token: String,
    /// What proves it.
    pub(crate) method: Option<Method>,
    pub(crate) proven_at: Option<OffsetDateTime>,
    pub(crate) seen_at: Option<OffsetDateTime>,
    pub(crate) checked_at: Option<OffsetDateTime>,
    /// What the last check missed, in the order it looked.
    pub(crate) problems: Vec<String>,
}

/// What a check found. The sentences are for the owner of the site, in the order it looked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Checked {
    /// This proves the site.
    Proven(Method),
    /// Nobody could look at what proved it before, so that proof stands.
    Stands(String),
    /// Nothing proves it.
    NotProven(Vec<String>),
}

pub(crate) async fn find(txn: &TenantTxn, project: ProjectId) -> Result<Option<Kept>, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let found = ownership::Entity::find()
        .filter(ownership::Column::WorkspaceId.eq(workspace))
        .filter(ownership::Column::ProjectId.eq(project.uuid()))
        .one(txn.conn())
        .await?;
    let Some(row) = found else {
        return Ok(None);
    };
    let problems = problem::Entity::find()
        .filter(problem::Column::WorkspaceId.eq(workspace))
        .filter(problem::Column::ProjectId.eq(project.uuid()))
        .order_by_asc(problem::Column::Position)
        .all(txn.conn())
        .await?;
    Ok(Some(Kept {
        token: row.token,
        method: row.method,
        proven_at: row.proven_at,
        seen_at: row.seen_at,
        checked_at: row.checked_at,
        problems: problems.into_iter().map(|one| one.text).collect(),
    }))
}

/// Keeps this token for a project of the workspace, unless somebody asked at the same moment and has one already.
pub(crate) async fn begin(
    txn: &TenantTxn,
    project: ProjectId,
    token: String,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let row = ownership::ActiveModel {
        project_id: Set(project.uuid()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        token: Set(token),
        method: Set(None),
        proven_at: Set(None),
        seen_at: Set(None),
        checked_at: Set(None),
        asked_at: Set(None),
        created_at: Set(now),
    };
    let insert = ownership::Entity::insert(row).on_conflict_do_nothing();
    insert.exec_without_returning(txn.conn()).await.map(drop)
}

/// Lets a check begin, unless another one of this site began a moment ago.
pub(crate) async fn may_look(
    txn: &TenantTxn,
    project: ProjectId,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    let before = now - BETWEEN_LOOKS;
    let is_time = Condition::any()
        .add(ownership::Column::AskedAt.is_null())
        .add(ownership::Column::AskedAt.lte(before));
    let begun = ownership::Entity::update_many()
        .col_expr(ownership::Column::AskedAt, Expr::value(now))
        .filter(ownership::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(ownership::Column::ProjectId.eq(project.uuid()))
        .filter(is_time)
        .exec(txn.conn())
        .await?;
    Ok(begun.rows_affected > 0)
}

/// Writes down what a check found. A proof that holds keeps the date it was first seen; one that is gone loses it.
pub(crate) async fn save(
    txn: &TenantTxn,
    project: ProjectId,
    checked: Checked,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let next = match &checked {
        Checked::Proven(_) => Some(now + NEXT_LOOK),
        Checked::Stands(_) => Some(now + SOONER),
        Checked::NotProven(_) => None,
    };
    look_again(txn, project, next).await?;
    let row = ownership::Entity::update_many();
    let (row, problems) = match checked {
        Checked::Proven(method) => {
            let before = Expr::col(ownership::Column::ProvenAt);
            let since = Func::coalesce([before, Expr::value(now)]);
            let row = row
                .col_expr(ownership::Column::Method, Expr::value(method.to_value()))
                .col_expr(ownership::Column::ProvenAt, since.into())
                .col_expr(ownership::Column::SeenAt, Expr::value(now));
            (row, Vec::new())
        }
        Checked::Stands(why) => (row, vec![why]),
        Checked::NotProven(problems) => {
            let never = || Expr::value(None::<OffsetDateTime>);
            let row = row
                .col_expr(ownership::Column::Method, Expr::value(None::<String>))
                .col_expr(ownership::Column::ProvenAt, never())
                .col_expr(ownership::Column::SeenAt, never());
            (row, problems)
        }
    };
    let saved = row
        .col_expr(ownership::Column::CheckedAt, Expr::value(now))
        .filter(ownership::Column::WorkspaceId.eq(workspace))
        .filter(ownership::Column::ProjectId.eq(project.uuid()))
        .exec(txn.conn())
        .await?;
    // The project went away while its site was read, so there is nothing to say about it.
    if saved.rows_affected == 0 {
        return Ok(());
    }
    problem::Entity::delete_many()
        .filter(problem::Column::WorkspaceId.eq(workspace))
        .filter(problem::Column::ProjectId.eq(project.uuid()))
        .exec(txn.conn())
        .await?;
    if problems.is_empty() {
        return Ok(());
    }
    let missed = (0..).zip(problems).map(|(position, text)| {
        let project_id = Set(project.uuid());
        problem::ActiveModel {
            project_id,
            position: Set(position),
            workspace_id: Set(workspace),
            text: Set(text),
        }
    });
    let insert = problem::Entity::insert_many(missed);
    insert.exec_without_returning(txn.conn()).await.map(drop)
}

/// Says when the server looks at the proof of a site again. No time: not by itself.
pub(crate) async fn look_again(
    txn: &TenantTxn,
    project: ProjectId,
    at: Option<OffsetDateTime>,
) -> Result<(), DbErr> {
    index::Entity::update_many()
        .col_expr(index::Column::LookAgainAt, Expr::value(at))
        .filter(index::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(index::Column::ProjectId.eq(project.uuid()))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// A proof whose next look is due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Due {
    pub(crate) project: ProjectId,
    pub(crate) workspace: WorkspaceId,
    pub(crate) since: OffsetDateTime,
}

/// The proofs of every workspace whose next look is due, the longest waiting first.
pub(crate) async fn due(txn: &Txn, now: OffsetDateTime) -> Result<Vec<Due>, DbErr> {
    let lines = index::Entity::find()
        .filter(index::Column::LookAgainAt.lte(now))
        .order_by_asc(index::Column::LookAgainAt)
        .limit(IN_ONE_TURN)
        .all(txn.conn())
        .await?;
    let due = lines.into_iter().filter_map(|line| {
        Some(Due {
            project: ProjectId(line.project_id),
            workspace: WorkspaceId(line.workspace_id),
            since: line.look_again_at?,
        })
    });
    Ok(due.collect())
}
