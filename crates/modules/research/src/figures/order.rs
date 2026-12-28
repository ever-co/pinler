// SPDX-License-Identifier: Apache-2.0
//! The order the answers of a project were stored in, for a reader that copies each of them once.
//!
//! The time a run completed is no such order: of two runs that complete at once, the later one may be readable first.
//! So a run gets its place under a lock of its project, and keeps it when its rows are made again.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::sea_query::{Expr, ExprTrait as _, OnConflict};
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _};

use crate::tables::answer_counter::{self, Column};
use crate::tables::run;

/// Gives runs of one project the next places, in the order they come here.
pub(super) async fn place(txn: &TenantTxn, runs: &[&run::Model]) -> Result<(), DbErr> {
    let Some(first) = runs.first() else {
        return Ok(());
    };
    let count = i64::try_from(runs.len()).unwrap_or(i64::MAX);
    let first = answer_counter::ActiveModel {
        workspace_id: Set(first.workspace_id),
        id: Set(first.project_id),
        runs: Set(count),
    };
    let counted = Expr::col((answer_counter::Entity, Column::Runs)).add(count);
    let counted = OnConflict::columns([Column::WorkspaceId, Column::Id])
        .value(Column::Runs, counted)
        .to_owned();
    let kept = answer_counter::Entity::insert(first)
        .on_conflict(counted)
        .exec_with_returning(txn.conn())
        .await?;
    for (run, place) in runs.iter().zip(kept.runs - count + 1..) {
        run::Entity::update_many()
            .col_expr(run::Column::AnswersOrder, Expr::value(place))
            .filter(run::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
            .filter(run::Column::Id.eq(run.id))
            .exec(txn.conn())
            .await?;
    }
    Ok(())
}
