// SPDX-License-Identifier: Apache-2.0
//! The deletion of what a project tracked: every prompt there when it began, and all that hangs on them. The rows go in
//! batches. What the samples of a batch cost in the month of the deletion, and how many were asked on its day, go over to
//! the row of the deletion in the same transaction, so the ceilings of the workspace count them once at every moment.

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{
    Alias, Expr, ExprTrait as _, Func, OnConflict, Query, SelectStatement, SimpleExpr,
};
use sea_orm::{QueryOrder, QuerySelect};
use time::{Date, OffsetDateTime};

use crate::domain::caps::day_of;
use crate::domain::month::Month;
use crate::store::pages::forget_uncited;
use crate::store::spend::ASKED;
use crate::tables::answers::{answer, page, slot};
use crate::tables::days::stale_day;
use crate::tables::judged::name_seen;
use crate::tables::setup::{engine, pause, prompt, retention};
use crate::tables::work::{comment, deletion, import, opportunity};

/// The slots or the answers one batch removes.
const BATCH: u64 = 500;
const ALREADY_OVER: &str = "the deletion that ran beside this one is over";
/// The comments that stay: companies are not removed.
const OF_A_COMPANY: &str = "company";

/// The deletion of a project that still runs.
pub(crate) async fn running(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<Option<deletion::Model>, DbErr> {
    deletion::Entity::find()
        .filter(deletion::Column::ProjectId.eq(project))
        .filter(deletion::Column::EndedAt.is_null())
        .one(txn.conn())
        .await
}

/// One deletion, whatever its project.
pub(crate) async fn deletion_row(
    txn: &TenantTxn,
    id: Uuid,
) -> Result<Option<deletion::Model>, DbErr> {
    deletion::Entity::find_by_id(id).one(txn.conn()).await
}

/// The prompts and the answers of a project.
pub(crate) async fn held(txn: &TenantTxn, project: Uuid) -> Result<(u64, u64), DbErr> {
    let prompts = prompt::Entity::find()
        .filter(prompt::Column::ProjectId.eq(project))
        .count(txn.conn())
        .await?;
    let answers = answer::Entity::find()
        .filter(answer::Column::ProjectId.eq(project))
        .count(txn.conn())
        .await?;
    Ok((prompts, answers))
}

/// The prompts a deletion removes. One added after it began stays.
fn doomed(row: &deletion::Model) -> SelectStatement {
    Query::select()
        .column(prompt::Column::Id)
        .from(prompt::Entity)
        .and_where(prompt::Column::ProjectId.eq(row.project_id))
        .and_where(prompt::Column::CreatedAt.lte(row.created_at))
        .to_owned()
}

/// A deletion that somebody asked for.
pub(crate) enum Begun {
    /// It begins with this request, which stopped so many imports.
    Now { row: deletion::Model, imports: u64 },
    /// Another request began it a moment earlier.
    Before(deletion::Model),
}

/// Starts the deletion of a project: its engines and prompts are off, its imports stop and its pause ends. A project has
/// one deletion at a time: of two requests that come together, the second finds the first one's.
pub(crate) async fn begin(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    project: Uuid,
    now: OffsetDateTime,
) -> Result<Begun, DbErr> {
    let conn = txn.conn();
    let (prompts, answers) = held(txn, project).await?;
    let id = ids.next();
    let row = deletion::ActiveModel {
        id: Set(id),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(project),
        ended_at: Set(None),
        prompts: Set(counted(prompts)),
        answers: Set(counted(answers)),
        month: Set(Month::of(now).first()),
        spent_micros: Set(0),
        day: Set(day_of(now)),
        asked: Set(0),
        created_at: Set(now),
        updated_at: Set(now),
    };
    deletion::Entity::insert(row)
        .on_conflict(OnConflict::new().do_nothing().to_owned())
        .exec_without_returning(conn)
        .await?;
    let row = running(txn, project).await?;
    let row = row.ok_or_else(|| DbErr::RecordNotFound(ALREADY_OVER.to_owned()))?;
    if row.id != id {
        return Ok(Begun::Before(row));
    }
    let stopped = import::Entity::delete_many()
        .filter(import::Column::ProjectId.eq(project))
        .exec(conn)
        .await?;
    pause::Entity::delete_many()
        .filter(pause::Column::ProjectId.eq(project))
        .exec(conn)
        .await?;
    engine::Entity::update_many()
        .col_expr(engine::Column::Enabled, Expr::value(false))
        .col_expr(
            engine::Column::LateSince,
            Expr::value(Option::<OffsetDateTime>::None),
        )
        .col_expr(engine::Column::UpdatedAt, Expr::value(now))
        .filter(engine::Column::ProjectId.eq(project))
        .exec(conn)
        .await?;
    prompt::Entity::update_many()
        .col_expr(prompt::Column::Enabled, Expr::value(false))
        .filter(prompt::Column::ProjectId.eq(project))
        .exec(conn)
        .await?;
    Ok(Begun::Now {
        row,
        imports: stopped.rows_affected,
    })
}

/// Removes the next batch of a deletion. True: rows are left.
pub(crate) async fn remove_some(
    txn: &TenantTxn,
    row: &deletion::Model,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    let conn = txn.conn();
    let slots: Vec<slot::Model> = slot::Entity::find()
        .filter(slot::Column::PromptId.in_subquery(doomed(row)))
        .order_by_asc(slot::Column::Id)
        .limit(BATCH)
        .all(conn)
        .await?;
    if !slots.is_empty() {
        let ids: Vec<Uuid> = slots.iter().map(|one| one.id).collect();
        let reported: Vec<(Uuid, i64)> = answer::Entity::find()
            .select_only()
            .column(answer::Column::SlotId)
            .column(answer::Column::ReportedCost)
            .filter(answer::Column::SlotId.is_in(ids.clone()))
            .filter(answer::Column::ReportedCost.is_not_null())
            .into_tuple()
            .all(conn)
            .await?;
        let (spent, asked) = went_out(row, &slots, &reported);
        answer::Entity::delete_many()
            .filter(answer::Column::SlotId.is_in(ids.clone()))
            .exec(conn)
            .await?;
        slot::Entity::delete_many()
            .filter(slot::Column::Id.is_in(ids))
            .exec(conn)
            .await?;
        deletion::Entity::update_many()
            .col_expr(
                deletion::Column::SpentMicros,
                Expr::col(deletion::Column::SpentMicros).add(spent),
            )
            .col_expr(
                deletion::Column::Asked,
                Expr::col(deletion::Column::Asked).add(asked),
            )
            .col_expr(deletion::Column::UpdatedAt, Expr::value(now))
            .filter(deletion::Column::Id.eq(row.id))
            .exec(conn)
            .await?;
        return Ok(true);
    }
    let answers: Vec<Uuid> = answer::Entity::find()
        .select_only()
        .column(answer::Column::Id)
        .filter(answer::Column::PromptId.in_subquery(doomed(row)))
        .order_by_asc(answer::Column::Id)
        .limit(BATCH)
        .into_tuple()
        .all(conn)
        .await?;
    if answers.is_empty() {
        return Ok(false);
    }
    answer::Entity::delete_many()
        .filter(answer::Column::Id.is_in(answers))
        .exec(conn)
        .await?;
    Ok(true)
}

/// What these slots cost in the month of the deletion, at what their supplier reported or else at their estimate, and how
/// many of them were asked on its day.
fn went_out(row: &deletion::Model, slots: &[slot::Model], reported: &[(Uuid, i64)]) -> (i64, i64) {
    let asked = slots.iter().filter(|one| ASKED.contains(&one.state));
    let (mut spent, mut on_the_day) = (0_i64, 0_i64);
    for slot in asked {
        let day = day_of(slot.updated_at);
        if day >= row.month {
            let charged = reported.iter().find(|(id, _)| *id == slot.id);
            let cost = charged.map(|(_, cost)| *cost).or(slot.price_estimate);
            spent = spent.saturating_add(cost.unwrap_or(0));
        }
        if day >= row.day {
            on_the_day += 1;
        }
    }
    (spent, on_the_day)
}

/// What a sample cost whose answer came back after its project was deleted.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LateCost {
    /// When its question went out.
    pub(crate) started_at: OffsetDateTime,
    /// What it was expected to cost, which its slot held.
    pub(crate) expected: u64,
    /// What it cost, now that the engine answered.
    pub(crate) cost: u64,
}

/// Puts right what a deletion counted for a sample that was still out. The deletion counted the expected cost of its slot
/// where the question went out in the month of the deletion, and nothing where it went out before.
pub(crate) async fn count_late(
    txn: &TenantTxn,
    project: Uuid,
    late: LateCost,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let last = deletion::Entity::find()
        .filter(deletion::Column::ProjectId.eq(project))
        .order_by_desc(deletion::Column::CreatedAt)
        .one(txn.conn())
        .await?;
    let Some(last) = last else {
        return Ok(());
    };
    let counted_then = if day_of(late.started_at) >= last.month {
        counted(late.expected)
    } else {
        0
    };
    let change = counted(late.cost).saturating_sub(counted_then);
    let spent = Expr::col(deletion::Column::SpentMicros).add(change);
    deletion::Entity::update_many()
        .col_expr(
            deletion::Column::SpentMicros,
            Func::greatest([spent, Expr::value(0_i64)]).into(),
        )
        .col_expr(deletion::Column::UpdatedAt, Expr::value(now))
        .filter(deletion::Column::Id.eq(last.id))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// Removes what is left once the slots and the answers are gone: the prompts with their day figures, the cited pages, the
/// names they set apart, the digests, the comments on them, and the engines that only removed answers named. The deletion ends with it.
pub(crate) async fn finish(
    txn: &TenantTxn,
    row: &deletion::Model,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let (conn, project) = (txn.conn(), row.project_id);
    page::Entity::delete_many()
        .filter(page::Column::ProjectId.eq(project))
        .filter(page::Column::CreatedAt.lte(row.created_at))
        .exec(conn)
        .await?;
    opportunity::Entity::delete_many()
        .filter(opportunity::Column::ProjectId.eq(project))
        .filter(opportunity::Column::CreatedAt.lte(row.created_at))
        .exec(conn)
        .await?;
    comment::Entity::delete_many()
        .filter(comment::Column::ProjectId.eq(project))
        .filter(comment::Column::SubjectKind.ne(OF_A_COMPANY))
        .filter(comment::Column::CreatedAt.lte(row.created_at))
        .exec(conn)
        .await?;
    prompt::Entity::delete_many()
        .filter(prompt::Column::Id.in_subquery(doomed(row)))
        .exec(conn)
        .await?;
    // A page that was read while the answers went is newer than the deletion.
    forget_uncited(txn, Some(project)).await?;
    name_seen::Entity::delete_many()
        .filter(name_seen::Column::ProjectId.eq(project))
        .exec(conn)
        .await?;
    stale_day::Entity::delete_many()
        .filter(stale_day::Column::ProjectId.eq(project))
        .filter(stale_day::Column::UpdatedAt.lte(row.created_at))
        .exec(conn)
        .await?;
    // No day is closed any more: what is imported next is counted from its first day on.
    retention::Entity::update_many()
        .col_expr(
            retention::Column::RemovedThrough,
            Expr::value(Option::<Date>::None),
        )
        .col_expr(
            retention::Column::GoneThrough,
            Expr::value(Option::<Date>::None),
        )
        .col_expr(
            retention::Column::LeavingThrough,
            Expr::value(Option::<Date>::None),
        )
        .col_expr(
            retention::Column::LeavesOn,
            Expr::value(Option::<Date>::None),
        )
        .col_expr(retention::Column::RemovedAnswers, Expr::value(0_i64))
        .col_expr(retention::Column::UpdatedAt, Expr::value(now))
        .filter(retention::Column::ProjectId.eq(project))
        .exec(conn)
        .await?;
    let named = Query::select()
        .column(answer::Column::EngineId)
        .from(answer::Entity)
        .and_where(answer::Column::ProjectId.eq(project))
        .to_owned();
    engine::Entity::delete_many()
        .filter(engine::Column::ProjectId.eq(project))
        .filter(engine::Column::Imported.eq(true))
        .filter(engine::Column::Id.not_in_subquery(named))
        .exec(conn)
        .await?;
    deletion::Entity::update_many()
        .col_expr(deletion::Column::EndedAt, Expr::value(now))
        .col_expr(deletion::Column::UpdatedAt, Expr::value(now))
        .filter(deletion::Column::Id.eq(row.id))
        .exec(conn)
        .await?;
    Ok(())
}

/// What the deleted samples of a month cost, of one project or of every project of the workspace.
pub(crate) async fn deleted_spend(
    txn: &TenantTxn,
    month: Month,
    project: Option<Uuid>,
) -> Result<u64, DbErr> {
    let mut found = deletion::Entity::find()
        .select_only()
        .column_as(whole_sum(deletion::Column::SpentMicros), "spent")
        .filter(deletion::Column::Month.eq(month.first()));
    if let Some(project) = project {
        found = found.filter(deletion::Column::ProjectId.eq(project));
    }
    let spent: Option<Option<i64>> = found.into_tuple().one(txn.conn()).await?;
    Ok(whole(spent.flatten()))
}

/// How many samples asked on this day were deleted, in the workspace.
pub(crate) async fn deleted_asked(txn: &TenantTxn, day: Date) -> Result<u64, DbErr> {
    let asked: Option<Option<i64>> = deletion::Entity::find()
        .select_only()
        .column_as(whole_sum(deletion::Column::Asked), "asked")
        .filter(deletion::Column::Day.eq(day))
        .into_tuple()
        .one(txn.conn())
        .await?;
    Ok(whole(asked.flatten()))
}

fn counted(number: u64) -> i64 {
    i64::try_from(number).unwrap_or(i64::MAX)
}

fn whole(sum: Option<i64>) -> u64 {
    sum.and_then(|sum| u64::try_from(sum).ok()).unwrap_or(0)
}

/// The sum of a column as a whole number: Postgres sums big numbers as decimals.
fn whole_sum(column: deletion::Column) -> SimpleExpr {
    Func::cast_as(Func::sum(Expr::col(column)), Alias::new("bigint")).into()
}
