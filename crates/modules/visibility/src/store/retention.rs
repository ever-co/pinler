// SPDX-License-Identifier: Apache-2.0
//! How long a project keeps its answers, which of them were told to leave, and their removal in batches. The row of a
//! project also says up to which day its answers were removed: the counts of those days are never made again, and no
//! answer comes back to them.

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, ExprTrait as _, Func, OnConflict, Query, SimpleExpr};
use sea_orm::{Condition, QueryOrder, QuerySelect};
use time::{Date, OffsetDateTime};

use crate::domain::caps::day_of;
use crate::domain::retention::Leaving;
use crate::store::figures::Days;
use crate::store::reading::UNJUDGED;
use crate::tables::answers::{answer, slot};
use crate::tables::days::stale_day;
use crate::tables::setup::retention;
use crate::tables::work::rebuild;

/// The first moment after a day.
fn ends(day: Date) -> OffsetDateTime {
    day.next_day().unwrap_or(Date::MAX).midnight().assume_utc()
}

fn up_to(project: Uuid, through: Date) -> Condition {
    Condition::all()
        .add(answer::Column::ProjectId.eq(project))
        .add(answer::Column::AskedAt.lt(ends(through)))
}

/// What the project says of its answers; none while no owner chose a time and none were told to leave.
pub(crate) async fn retention_of(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<Option<retention::Model>, DbErr> {
    retention::Entity::find()
        .filter(retention::Column::ProjectId.eq(project))
        .one(txn.conn())
        .await
}

/// Whether every answer from a day on is still kept, so what is read from the answers themselves is whole.
pub(crate) async fn is_kept_from(txn: &TenantTxn, project: Uuid, day: Date) -> Result<bool, DbErr> {
    let row = retention_of(txn, project).await?;
    let removed = row.and_then(|row| row.removed_through);
    Ok(removed.is_none_or(|through| through < day))
}

/// The answers a project told to leave.
pub(crate) fn told(row: Option<&retention::Model>) -> Option<Leaving> {
    let row = row?;
    Some(Leaving {
        through: row.leaving_through?,
        on: row.leaves_on?,
    })
}

/// Changes the row of a project, or makes it.
async fn put(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    project: Uuid,
    now: OffsetDateTime,
    change: impl FnOnce(&mut retention::ActiveModel),
    columns: impl IntoIterator<Item = retention::Column>,
) -> Result<(), DbErr> {
    let mut row = retention::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(project),
        chosen: Set(false),
        months: Set(None),
        removed_through: Set(None),
        gone_through: Set(None),
        leaving_through: Set(None),
        leaves_on: Set(None),
        removed_answers: Set(0),
        created_at: Set(now),
        updated_at: Set(now),
    };
    change(&mut row);
    let columns = columns.into_iter().chain([retention::Column::UpdatedAt]);
    let again = OnConflict::columns([retention::Column::WorkspaceId, retention::Column::ProjectId])
        .update_columns(columns)
        .to_owned();
    retention::Entity::insert(row)
        .on_conflict(again)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

/// Keeps the answers of a project for so many months, as an owner chose; none keeps everything. What was told to leave
/// under the time before is taken back, so whatever leaves under this one is told for two whole weeks.
pub(crate) async fn keep_for(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    project: Uuid,
    months: Option<i32>,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let change = |row: &mut retention::ActiveModel| {
        row.chosen = Set(true);
        row.months = Set(months);
    };
    let columns = [
        retention::Column::Chosen,
        retention::Column::Months,
        retention::Column::LeavingThrough,
        retention::Column::LeavesOn,
    ];
    put(txn, ids, project, now, change, columns).await
}

/// Keeps what was told to leave, or that nothing is.
pub(crate) async fn tell(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    project: Uuid,
    leaving: Option<Leaving>,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let change = |row: &mut retention::ActiveModel| {
        row.leaving_through = Set(leaving.map(|one| one.through));
        row.leaves_on = Set(leaving.map(|one| one.on));
    };
    let columns = [
        retention::Column::LeavingThrough,
        retention::Column::LeavesOn,
    ];
    put(txn, ids, project, now, change, columns).await
}

/// Says that the answers up to a day leave now, so its counts stay as they are.
pub(crate) async fn close_days(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    project: Uuid,
    through: Date,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let change = |row: &mut retention::ActiveModel| row.removed_through = Set(Some(through));
    let columns = [retention::Column::RemovedThrough];
    put(txn, ids, project, now, change, columns).await
}

/// Opens the days that were closed for answers which stay after all, so they are counted again, take imported answers
/// and are not shown as gone. The days up to the last one an answer left from stay closed, that one too: their figures
/// could only be counted from what is left. The database reads that day itself, after a removal that still runs.
pub(crate) async fn open_days(
    txn: &TenantTxn,
    project: Uuid,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    retention::Entity::update_many()
        .col_expr(
            retention::Column::RemovedThrough,
            Expr::col(retention::Column::GoneThrough),
        )
        .col_expr(retention::Column::UpdatedAt, Expr::value(now))
        .filter(retention::Column::ProjectId.eq(project))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// Whether the answers up to a day are still told to leave. An owner who chooses another time waits until this
/// transaction ends, and the days it removed from stay closed then.
pub(crate) async fn still_told(
    txn: &TenantTxn,
    project: Uuid,
    through: Date,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    let told = retention::Entity::update_many()
        .col_expr(retention::Column::UpdatedAt, Expr::value(now))
        .filter(retention::Column::ProjectId.eq(project))
        .filter(retention::Column::LeavingThrough.gte(through))
        .exec(txn.conn())
        .await?;
    Ok(told.rows_affected > 0)
}

/// Keeps what a batch of the removal that runs took away, and the last day it took from.
pub(crate) async fn count_removed(
    txn: &TenantTxn,
    project: Uuid,
    (answers, last): (u64, Date),
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let answers = i64::try_from(answers).unwrap_or(i64::MAX);
    retention::Entity::update_many()
        .col_expr(
            retention::Column::RemovedAnswers,
            Expr::col(retention::Column::RemovedAnswers).add(answers),
        )
        .col_expr(
            retention::Column::GoneThrough,
            Func::greatest([Expr::col(retention::Column::GoneThrough), Expr::value(last)]).into(),
        )
        .col_expr(retention::Column::UpdatedAt, Expr::value(now))
        .filter(retention::Column::ProjectId.eq(project))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// Ends the count of what a removal took away; the days it took from stay known.
pub(crate) async fn end_count(
    txn: &TenantTxn,
    project: Uuid,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    retention::Entity::update_many()
        .col_expr(retention::Column::RemovedAnswers, Expr::value(0_i64))
        .col_expr(retention::Column::UpdatedAt, Expr::value(now))
        .filter(retention::Column::ProjectId.eq(project))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// The day the oldest answer of a project was asked.
pub(crate) async fn oldest_answer(txn: &TenantTxn, project: Uuid) -> Result<Option<Date>, DbErr> {
    let oldest: Option<OffsetDateTime> = answer::Entity::find()
        .select_only()
        .column(answer::Column::AskedAt)
        .filter(answer::Column::ProjectId.eq(project))
        .order_by_asc(answer::Column::AskedAt)
        .limit(1)
        .into_tuple()
        .one(txn.conn())
        .await?;
    Ok(oldest.map(day_of))
}

/// The answers of a project asked up to a day.
pub(crate) async fn answers_through(
    txn: &TenantTxn,
    project: Uuid,
    through: Date,
) -> Result<u64, DbErr> {
    let found = answer::Entity::find().filter(up_to(project, through));
    found.count(txn.conn()).await
}

/// Whether a day up to this one still waits to be counted.
pub(crate) async fn uncounted_through(
    txn: &TenantTxn,
    project: Uuid,
    through: Date,
) -> Result<bool, DbErr> {
    let waiting = stale_day::Entity::find()
        .filter(stale_day::Column::ProjectId.eq(project))
        .filter(stale_day::Column::Day.lte(through))
        .count(txn.conn())
        .await?;
    Ok(waiting > 0)
}

/// Whether an answer up to a day still waits to be read, so its day would say for good that it named nobody. One that
/// was read, and whose judge left a company for later, does not count: it says what it can.
pub(crate) async fn unread_through(
    txn: &TenantTxn,
    project: Uuid,
    through: Date,
) -> Result<bool, DbErr> {
    unread_of(txn, project, up_to(project, through)).await
}

/// The same for the answers from one day to another.
pub(crate) async fn unread_between(
    txn: &TenantTxn,
    project: Uuid,
    days: Days,
) -> Result<bool, DbErr> {
    let starts = days.from.midnight().assume_utc();
    let asked = up_to(project, days.to).add(answer::Column::AskedAt.gte(starts));
    unread_of(txn, project, asked).await
}

/// Whether one of these answers still waits to be read.
async fn unread_of(txn: &TenantTxn, project: Uuid, asked: Condition) -> Result<bool, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let asked = Query::select()
        .column(answer::Column::Id)
        .from(answer::Entity)
        .cond_where(asked.add(answer::Column::WorkspaceId.eq(workspace)))
        .to_owned();
    let waiting = rebuild::Entity::find()
        .filter(rebuild::Column::WorkspaceId.eq(workspace))
        .filter(rebuild::Column::ProjectId.eq(project))
        .filter(rebuild::Column::Reason.ne(UNJUDGED))
        .filter(rebuild::Column::AnswerId.in_subquery(asked))
        .one(txn.conn())
        .await?;
    Ok(waiting.is_some())
}

/// Removes the oldest `most` answers up to a day, with their searches, links, extras and verdicts. What the supplier
/// charged for each stays with its sample, so the cost of its month does not change. Says how many went and the last day
/// they were asked on; none, and none are left.
pub(crate) async fn remove_some(
    txn: &TenantTxn,
    project: Uuid,
    through: Date,
    most: u64,
) -> Result<Option<(u64, Date)>, DbErr> {
    let conn = txn.conn();
    let found: Vec<(Uuid, OffsetDateTime)> = answer::Entity::find()
        .select_only()
        .column(answer::Column::Id)
        .column(answer::Column::AskedAt)
        .filter(up_to(project, through))
        .order_by_asc(answer::Column::AskedAt)
        .limit(most)
        .into_tuple()
        .all(conn)
        .await?;
    let Some(last) = found.last().map(|(_, asked_at)| day_of(*asked_at)) else {
        return Ok(None);
    };
    let leaving: Vec<Uuid> = found.into_iter().map(|(id, _)| id).collect();
    let charged = Query::select()
        .column((answer::Entity, answer::Column::ReportedCost))
        .from(answer::Entity)
        .and_where(
            Expr::col((answer::Entity, answer::Column::SlotId))
                .equals((slot::Entity, slot::Column::Id)),
        )
        .limit(1)
        .to_owned();
    let charged = SimpleExpr::SubQuery(None, Box::new(charged.into()));
    let cost = Func::coalesce([charged, Expr::col(slot::Column::PriceEstimate)]);
    slot::Entity::update_many()
        .col_expr(slot::Column::PriceEstimate, cost.into())
        .col_expr(slot::Column::AnswerId, Expr::value(Option::<Uuid>::None))
        .filter(slot::Column::AnswerId.is_in(leaving.iter().copied()))
        .exec(conn)
        .await?;
    let gone = answer::Entity::delete_many()
        .filter(answer::Column::Id.is_in(leaving))
        .exec(conn)
        .await?;
    Ok(Some((gone.rows_affected, last)))
}
