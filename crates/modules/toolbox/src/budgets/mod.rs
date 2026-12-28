// SPDX-License-Identifier: Apache-2.0
//! Budgets: the most a workspace, and each of its integration keys, may spend on tools in a day and in a month. A run
//! that could pass one is refused before it starts, and so is every further call of a run: its next tool after a miss and
//! each call of a recipe. What was spent is what the runs of the period cost, and what the runs that go on still hold:
//! the most each was priced at, until it ends. A run whose outcome is not known keeps what it held.
//!
//! The check and the row of the run it allows are written in one transaction, which holds the workspace first: two runs
//! started together are checked one after the other. Without a budget there is nothing to hold.

pub(crate) mod table;

use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn, workspaces};
use ever_pinler_toolbox_api::{BudgetOf, BudgetSpan, over_budget, price_unknown};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, Func, OnConflict};
use sea_orm::{Condition, QuerySelect as _};
use time::{Date, OffsetDateTime, Time};

use crate::runs::table as run;
use table::{ActiveModel, Column, Entity, Model};

/// The holder of the budget of the whole workspace.
pub(crate) const WORKSPACE: &str = "workspace";

/// The holder of the budget of the integration key that started a run, if one did: runs name their starter the same way.
fn key_of_starter(started_by: &str) -> Option<String> {
    started_by
        .starts_with("key:")
        .then(|| started_by.to_owned())
}

fn own(txn: &TenantTxn) -> Select<Entity> {
    let workspace = txn.scope().workspace().uuid();
    Entity::find().filter(Column::WorkspaceId.eq(workspace))
}

/// The budgets of the workspace, the workspace's own first.
pub(crate) async fn all(txn: &TenantTxn) -> Result<Vec<Model>, DbErr> {
    let mut budgets = own(txn).all(txn.conn()).await?;
    budgets.sort_by_key(|budget| (budget.holder != WORKSPACE, budget.holder.clone()));
    Ok(budgets)
}

/// Sets the budget of a holder, or takes it away when it holds no limit.
pub(crate) async fn set(txn: &TenantTxn, budget: Model) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    if budget.day_usd.is_none() && budget.month_usd.is_none() {
        let gone = Entity::delete_many()
            .filter(Column::WorkspaceId.eq(workspace))
            .filter(Column::Holder.eq(budget.holder));
        return gone.exec(txn.conn()).await.map(drop);
    }
    let mut row = ActiveModel::from(budget);
    row.workspace_id = Set(workspace);
    let replace = OnConflict::columns([Column::WorkspaceId, Column::Holder])
        .update_columns([
            Column::DayUsd,
            Column::MonthUsd,
            Column::ChangedAt,
            Column::ChangedBy,
        ])
        .to_owned();
    Entity::insert(row)
        .on_conflict(replace)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

/// Lets the changes of the budgets of a workspace, and the runs checked against them, go on one after the other: whoever
/// is second waits here until the transaction of the first one ends.
async fn hold(txn: &TenantTxn) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace();
    if workspaces::hold(txn, workspace).await? {
        return Ok(());
    }
    Err(DbErr::RecordNotFound(format!("workspace {workspace}")))
}

/// Whether this budget lets its holder spend more than the one there is: a limit is higher, or gone. The workspace stays
/// held until the transaction ends, so no other change comes between the answer and the writing.
pub(crate) async fn is_raise(txn: &TenantTxn, budget: &Model) -> Result<bool, DbErr> {
    hold(txn).await?;
    let same_holder = own(txn).filter(Column::Holder.eq(budget.holder.as_str()));
    let Some(present) = same_holder.one(txn.conn()).await? else {
        return Ok(false);
    };
    let is_higher = |present: Option<f64>, next: Option<f64>| {
        present.is_some_and(|present| next.is_none_or(|next| next > present))
    };
    let for_the_day = is_higher(present.day_usd, budget.day_usd);
    Ok(for_the_day || is_higher(present.month_usd, budget.month_usd))
}

/// The first moment of the day and of the month of `now`, in UTC.
pub(crate) fn periods(now: OffsetDateTime) -> (OffsetDateTime, OffsetDateTime) {
    let now = now.to_offset(time::UtcOffset::UTC);
    let day = now.replace_time(Time::MIDNIGHT);
    let first = Date::from_calendar_date(now.year(), now.month(), 1).unwrap_or(now.date());
    (day, first.midnight().assume_utc())
}

/// What the runs of the workspace, or of one integration key, cost since `since`, with what those going on still hold.
/// A run counts from its start or its last call on, so one that goes on into a new month is not missing there. A run
/// named in `except` is left out.
pub(crate) async fn spent(
    txn: &TenantTxn,
    since: OffsetDateTime,
    holder: &str,
    except: Option<Uuid>,
) -> Result<f64, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let sum = |column: run::Column| Expr::expr(Func::sum(Expr::col(column)));
    let counts = Condition::any()
        .add(run::Column::StartedAt.gte(since))
        .add(run::Column::AskedAt.gte(since));
    let mut query = run::Entity::find()
        .select_only()
        .column_as(sum(run::Column::CostUsd), "spent")
        .column_as(sum(run::Column::HeldUsd), "held")
        .filter(run::Column::WorkspaceId.eq(workspace))
        .filter(counts);
    if holder != WORKSPACE {
        query = query.filter(run::Column::StartedBy.eq(holder));
    }
    if let Some(except) = except {
        query = query.filter(run::Column::Id.ne(except));
    }
    let found: Option<(Option<f64>, Option<f64>)> = query.into_tuple().one(txn.conn()).await?;
    let (spent, held) = found.unwrap_or_default();
    Ok(spent.unwrap_or_default() + held.unwrap_or_default())
}

/// What is asked of the budgets: who started the run, the most it can cost when that is known, and the run itself when it
/// is written already, so that what it holds is not counted twice.
pub(crate) struct Asked<'a> {
    pub(crate) started_by: &'a str,
    pub(crate) most: Option<f64>,
    pub(crate) run: Option<Uuid>,
}

impl<'a> Asked<'a> {
    /// A run that is not written yet.
    pub(crate) const fn new(started_by: &'a str, most: Option<f64>) -> Self {
        Self {
            started_by,
            most,
            run: None,
        }
    }
}

/// Refuses a run, or a further call of one, that could pass a budget of the workspace or of the key that started it. A
/// call of unknown price is refused only where there is a budget. The workspace stays held until the transaction ends,
/// so a second check of it waits there and counts the run the first one wrote after its check.
pub(crate) async fn check(
    txn: &TenantTxn,
    asked: &Asked<'_>,
    now: OffsetDateTime,
) -> Result<Result<(), Problem>, DbErr> {
    let holders = [Some(WORKSPACE.to_owned()), key_of_starter(asked.started_by)];
    let (day, month) = periods(now);
    let budgets = own(txn).all(txn.conn()).await?;
    let budgets: Vec<Model> = budgets
        .into_iter()
        .filter(|budget| holders.contains(&Some(budget.holder.clone())))
        .collect();
    if budgets.is_empty() {
        return Ok(Ok(()));
    }
    hold(txn).await?;
    for budget in budgets {
        let Some(most) = asked.most else {
            return Ok(Err(price_unknown()));
        };
        let limits = [
            (budget.day_usd, day, BudgetSpan::Today),
            (budget.month_usd, month, BudgetSpan::ThisMonth),
        ];
        for (limit, since, span) in limits {
            let Some(limit) = limit else {
                continue;
            };
            if spent(txn, since, &budget.holder, asked.run).await? + most > limit {
                let whose = if budget.holder == WORKSPACE {
                    BudgetOf::Workspace
                } else {
                    BudgetOf::Key
                };
                return Ok(Err(over_budget(whose, span)));
            }
        }
    }
    Ok(Ok(()))
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn a_day_and_a_month_start_at_midnight_in_utc() {
        let (day, month) = periods(datetime!(2026-03-02 09:00 +02:00));
        assert_eq!(
            (day, month),
            (
                datetime!(2026-03-02 00:00 UTC),
                datetime!(2026-03-01 00:00 UTC)
            )
        );
    }
}
