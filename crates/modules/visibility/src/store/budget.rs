// SPDX-License-Identifier: Apache-2.0
//! What the workspace of a transaction spent this month and asked today, the plans its ceilings come from, and the rest
//! of a route that keeps failing.

use std::collections::BTreeMap;

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Alias, Expr, Func, SimpleExpr};
use sea_orm::{ExprTrait as _, QuerySelect};
use time::{OffsetDateTime, Time};

use crate::domain::caps::day_of;
use crate::domain::ceilings::{
    Budget, FAILURES_IN_A_ROW, PlannedEngine, ProjectPlan, monthly_ceiling, planned_a_day,
    projected_a_month,
};
use crate::domain::month::Month;
use crate::store::deletions::{deleted_asked, deleted_spend};
use crate::store::spend::{ASKED, asked_in, reported};
use crate::tables::answers::{answer, slot};
use crate::tables::kinds::CallKind;
use crate::tables::setup::{engine, prompt};
use crate::tables::work::model_call;

/// What the workspace may spend: `set_micros` is the ceiling it set, `prompts_cap` the prompts a project asks.
pub(crate) async fn budget(
    txn: &TenantTxn,
    set_micros: Option<u64>,
    prompts_cap: u32,
    now: OffsetDateTime,
) -> Result<Budget, DbErr> {
    let plans = plans(txn, prompts_cap).await?;
    let ceiling_micros = monthly_ceiling(set_micros, projected_a_month(&plans));
    Ok(Budget {
        ceiling_micros,
        spent_micros: spent_this_month(txn, now).await?,
        planned_a_day: planned_a_day(&plans),
        asked_today: asked_today(txn, now).await?,
    })
}

/// The plan of every project of the workspace: its prompts that are asked and its engines that are on.
async fn plans(txn: &TenantTxn, prompts_cap: u32) -> Result<Vec<ProjectPlan>, DbErr> {
    let conn = txn.conn();
    let prompts: BTreeMap<Uuid, i64> = prompt::Entity::find()
        .select_only()
        .column(prompt::Column::ProjectId)
        .column_as(prompt::Column::Id.count(), "prompts")
        .filter(prompt::Column::Enabled.eq(true))
        .group_by(prompt::Column::ProjectId)
        .into_tuple::<(Uuid, i64)>()
        .all(conn)
        .await?
        .into_iter()
        .collect();
    let engines = engine::Entity::find()
        .filter(engine::Column::Enabled.eq(true))
        .all(conn)
        .await?;
    let mut by_project: BTreeMap<Uuid, Vec<PlannedEngine>> = BTreeMap::new();
    for one in engines {
        let planned = PlannedEngine {
            samples_per_day: u64::try_from(one.samples_per_day).unwrap_or(0),
            sample_micros: one
                .sample_micros
                .and_then(|micros| u64::try_from(micros).ok()),
        };
        by_project.entry(one.project_id).or_default().push(planned);
    }
    let cap = u64::from(prompts_cap);
    let plans = by_project.into_iter().map(|(project, engines)| {
        let on = prompts.get(&project).copied().unwrap_or(0);
        ProjectPlan {
            prompts: std::cmp::min(u64::try_from(on).unwrap_or(0), cap),
            engines,
        }
    });
    Ok(plans.collect())
}

/// What the samples asked this month and the judge's readings of this month cost, the deleted samples included. A sample
/// costs what its supplier reported for its answer, and its estimate when the supplier said nothing.
async fn spent_this_month(txn: &TenantTxn, now: OffsetDateTime) -> Result<u64, DbErr> {
    let conn = txn.conn();
    let month = Month::of(now);
    let estimated: Option<i64> = slot::Entity::find()
        .select_only()
        .column_as(whole_sum(Expr::col(slot::Column::PriceEstimate)), "spent")
        .filter(slot::Column::Id.in_subquery(asked_in(month, None)))
        .filter(slot::Column::Id.not_in_subquery(reported()))
        .into_tuple()
        .one(conn)
        .await?
        .flatten();
    let charged: Option<i64> = answer::Entity::find()
        .select_only()
        .column_as(whole_sum(Expr::col(answer::Column::ReportedCost)), "spent")
        .filter(answer::Column::SlotId.in_subquery(asked_in(month, None)))
        .into_tuple()
        .one(conn)
        .await?
        .flatten();
    let readings: Option<i64> = model_call::Entity::find()
        .select_only()
        .column_as(
            whole_sum(Expr::col(model_call::Column::PriceMicros)),
            "spent",
        )
        .filter(model_call::Column::Kind.eq(CallKind::Judge))
        .filter(model_call::Column::Day.gte(month.first()))
        .filter(model_call::Column::Day.lt(month.next()))
        .into_tuple()
        .one(conn)
        .await?
        .flatten();
    let spent = [estimated, charged, readings].into_iter().flatten();
    let deleted = deleted_spend(txn, month, None).await?;
    Ok(spent
        .map(|micros| u64::try_from(micros).unwrap_or(0))
        .fold(deleted, u64::saturating_add))
}

/// The samples asked since midnight UTC, those deleted since included.
async fn asked_today(txn: &TenantTxn, now: OffsetDateTime) -> Result<u64, DbErr> {
    let there = slot::Entity::find()
        .filter(slot::Column::State.is_in(ASKED))
        .filter(slot::Column::UpdatedAt.gte(now.replace_time(Time::MIDNIGHT)))
        .count(txn.conn())
        .await?;
    Ok(there.saturating_add(deleted_asked(txn, day_of(now)).await?))
}

/// The engines of the workspace that ask the same route of the same plugin as this one.
async fn route_engines(txn: &TenantTxn, of: &engine::Model) -> Result<Vec<Uuid>, DbErr> {
    engine::Entity::find()
        .select_only()
        .column(engine::Column::Id)
        .filter(engine::Column::PluginId.eq(of.plugin_id.clone()))
        .filter(engine::Column::EngineKey.eq(of.engine_key.clone()))
        .into_tuple()
        .all(txn.conn())
        .await
}

/// Counts a failed attempt on the route of this engine in the workspace. Every fifth in a row since its last answer puts
/// the route to rest until `until`. True: it rests.
pub(crate) async fn failed_attempt(
    txn: &TenantTxn,
    of: &engine::Model,
    now: OffsetDateTime,
    until: OffsetDateTime,
) -> Result<bool, DbErr> {
    let engines = route_engines(txn, of).await?;
    let failures = Expr::col(engine::Column::FailuresInARow);
    engine::Entity::update_many()
        .col_expr(engine::Column::FailuresInARow, failures.add(1))
        .col_expr(engine::Column::FailedAt, Expr::value(now))
        .filter(engine::Column::Id.is_in(engines.clone()))
        .exec(txn.conn())
        .await?;
    let most: Option<i32> = engine::Entity::find()
        .select_only()
        .column_as(engine::Column::FailuresInARow.max(), "most")
        .filter(engine::Column::Id.is_in(engines.clone()))
        .into_tuple()
        .one(txn.conn())
        .await?
        .flatten();
    let failures = most.and_then(|most| u64::try_from(most).ok()).unwrap_or(0);
    let rests = failures > 0 && failures.is_multiple_of(FAILURES_IN_A_ROW);
    if rests {
        engine::Entity::update_many()
            .col_expr(engine::Column::PausedUntil, Expr::value(until))
            .filter(engine::Column::Id.is_in(engines))
            .exec(txn.conn())
            .await?;
    }
    Ok(rests)
}

/// The route of this engine answered: its failed attempts in a row start again.
pub(crate) async fn came_back(txn: &TenantTxn, of: &engine::Model) -> Result<(), DbErr> {
    let engines = route_engines(txn, of).await?;
    engine::Entity::update_many()
        .col_expr(engine::Column::FailuresInARow, Expr::value(0))
        .filter(engine::Column::Id.is_in(engines))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// The sum of a column as a whole number: Postgres sums big numbers as decimals.
fn whole_sum(column: Expr) -> SimpleExpr {
    Func::cast_as(Func::sum(column), Alias::new("bigint")).into()
}
