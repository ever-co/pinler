// SPDX-License-Identifier: Apache-2.0
//! The model calls of this module: each is written down before it goes out, so the daily caps count it at once, and
//! completed when its answer is back. The rows are the module's ledger.

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Alias, Func, SimpleExpr};
use sea_orm::{FromQueryResult, QueryOrder, QuerySelect};
use time::{Date, OffsetDateTime};

use crate::domain::caps::day_of;
use crate::tables::kinds::{CallKind, CallOutcome};
use crate::tables::work::model_call;

/// How a call ended, as the service told it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CallEnd {
    pub(crate) outcome: CallOutcome,
    pub(crate) answered_by: Option<String>,
    pub(crate) input_tokens: Option<u64>,
    pub(crate) output_tokens: Option<u64>,
    pub(crate) price_micros: Option<i64>,
}

impl CallEnd {
    /// A call that ended without an answer.
    pub(crate) const fn without_answer(outcome: CallOutcome) -> Self {
        Self {
            outcome,
            answered_by: None,
            input_tokens: None,
            output_tokens: None,
            price_micros: None,
        }
    }
}

/// The calls of one kind on one day, summed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, FromQueryResult)]
pub(crate) struct KindTotal {
    pub(crate) kind: CallKind,
    pub(crate) calls: i64,
    pub(crate) input_tokens: Option<i64>,
    pub(crate) output_tokens: Option<i64>,
    pub(crate) price_micros: Option<i64>,
}

/// The calls of a kind the workspace of the transaction made on the day of `now`.
pub(crate) async fn used_today(
    txn: &TenantTxn,
    kind: CallKind,
    now: OffsetDateTime,
) -> Result<u64, DbErr> {
    model_call::Entity::find()
        .filter(model_call::Column::Kind.eq(kind))
        .filter(model_call::Column::Day.eq(day_of(now)))
        .count(txn.conn())
        .await
}

/// Writes a call down before it goes out.
pub(crate) async fn reserve(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    now: OffsetDateTime,
    project: Uuid,
    kind: CallKind,
    plugin: &str,
) -> Result<Uuid, DbErr> {
    let row = model_call::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(project),
        kind: Set(kind),
        day: Set(day_of(now)),
        plugin_id: Set(plugin.to_owned()),
        answered_by: Set(None),
        input_tokens: Set(None),
        output_tokens: Set(None),
        price_micros: Set(None),
        outcome: Set(CallOutcome::Started),
        created_at: Set(now),
        updated_at: Set(now),
    };
    Ok(row.insert(txn.conn()).await?.id)
}

/// Completes a call with what came back. A call that is not there any more is left alone.
pub(crate) async fn finish(
    txn: &TenantTxn,
    call: Uuid,
    end: CallEnd,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let tokens = |count: Option<u64>| count.and_then(|count| i64::try_from(count).ok());
    let mut answered_by = end.answered_by;
    if let Some(name) = &mut answered_by {
        *name = name.chars().take(200).collect();
    }
    model_call::Entity::update_many()
        .col_expr(model_call::Column::Outcome, Expr::value(end.outcome))
        .col_expr(model_call::Column::AnsweredBy, Expr::value(answered_by))
        .col_expr(
            model_call::Column::InputTokens,
            Expr::value(tokens(end.input_tokens)),
        )
        .col_expr(
            model_call::Column::OutputTokens,
            Expr::value(tokens(end.output_tokens)),
        )
        .col_expr(
            model_call::Column::PriceMicros,
            Expr::value(end.price_micros),
        )
        .col_expr(model_call::Column::UpdatedAt, Expr::value(now))
        .filter(model_call::Column::Id.eq(call))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// The calls of a project on a day by kind, every outcome together.
pub(crate) async fn day_totals(
    txn: &TenantTxn,
    project: Uuid,
    day: Date,
) -> Result<Vec<KindTotal>, DbErr> {
    totals_between(txn, project, day, day.next_day().unwrap_or(Date::MAX)).await
}

/// The calls of a project from the day `from` until the day `until`, that one left out, by kind, every outcome together.
pub(crate) async fn totals_between(
    txn: &TenantTxn,
    project: Uuid,
    from: Date,
    until: Date,
) -> Result<Vec<KindTotal>, DbErr> {
    model_call::Entity::find()
        .select_only()
        .column(model_call::Column::Kind)
        .column_as(model_call::Column::Id.count(), "calls")
        .column_as(whole_sum(model_call::Column::InputTokens), "input_tokens")
        .column_as(whole_sum(model_call::Column::OutputTokens), "output_tokens")
        .column_as(whole_sum(model_call::Column::PriceMicros), "price_micros")
        .filter(model_call::Column::ProjectId.eq(project))
        .filter(model_call::Column::Day.gte(from))
        .filter(model_call::Column::Day.lt(until))
        .group_by(model_call::Column::Kind)
        .order_by_asc(model_call::Column::Kind)
        .into_model::<KindTotal>()
        .all(txn.conn())
        .await
}

/// The sum of a column as a whole number: Postgres sums big numbers as decimals.
fn whole_sum(column: model_call::Column) -> SimpleExpr {
    Func::cast_as(Func::sum(Expr::col(column)), Alias::new("bigint")).into()
}
