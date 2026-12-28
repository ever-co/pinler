// SPDX-License-Identifier: Apache-2.0
//! What was spent in a month: the samples asked, at their estimate and at what their suppliers reported, by prompt and
//! engine. A sample counts what its supplier reported, and its estimate when the supplier said nothing.

use std::collections::BTreeMap;

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Alias, Expr, Func, Query, SelectStatement, SimpleExpr};
use sea_orm::{QueryOrder, QuerySelect};

use crate::domain::month::Month;
use crate::tables::answers::{answer, slot};
use crate::tables::kinds::SlotState;
use crate::tables::setup::prompt;

/// The states of a slot whose question went out, or may have.
pub(crate) const ASKED: [SlotState; 5] = [
    SlotState::Running,
    SlotState::Answered,
    SlotState::Refused,
    SlotState::Empty,
    SlotState::Failed,
];

/// What the samples of one prompt on one engine cost in a month, in millionths of a US dollar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct PairSpend {
    pub(crate) samples: u64,
    /// What their plugin said before each question.
    pub(crate) estimate_micros: u64,
    /// The samples whose supplier reported a cost, and what it reported.
    pub(crate) reported_samples: u64,
    pub(crate) reported_micros: u64,
    /// The reported cost of each sample where there is one, else its estimate.
    pub(crate) counted_micros: u64,
}

/// The prompt and the engine of a pair.
pub(crate) type Pair = (Uuid, Uuid);

/// The slots asked in a month, of one project or of every project of the workspace.
pub(crate) fn asked_in(month: Month, project: Option<Uuid>) -> SelectStatement {
    let mut asked = Query::select();
    asked
        .column(slot::Column::Id)
        .from(slot::Entity)
        .and_where(slot::Column::State.is_in(ASKED))
        .and_where(slot::Column::UpdatedAt.gte(month.starts()))
        .and_where(slot::Column::UpdatedAt.lt(month.ends()));
    if let Some(project) = project {
        asked.and_where(slot::Column::ProjectId.eq(project));
    }
    asked
}

/// The slots whose answer came with a reported cost.
pub(crate) fn reported() -> SelectStatement {
    Query::select()
        .column(answer::Column::SlotId)
        .from(answer::Entity)
        .and_where(answer::Column::SlotId.is_not_null())
        .and_where(answer::Column::ReportedCost.is_not_null())
        .to_owned()
}

/// The samples of a month by prompt and engine, of one project or of every project of the workspace.
pub(crate) async fn by_pair(
    txn: &TenantTxn,
    month: Month,
    project: Option<Uuid>,
) -> Result<BTreeMap<Pair, PairSpend>, DbErr> {
    let conn = txn.conn();
    let estimated: Vec<(Uuid, Uuid, i64, Option<i64>)> = slot::Entity::find()
        .select_only()
        .column(slot::Column::PromptId)
        .column(slot::Column::EngineId)
        .column_as(slot::Column::Id.count(), "samples")
        .column_as(whole_sum(slot::Column::PriceEstimate), "estimate")
        .filter(slot::Column::Id.in_subquery(asked_in(month, project)))
        .group_by(slot::Column::PromptId)
        .group_by(slot::Column::EngineId)
        .into_tuple()
        .all(conn)
        .await?;
    let estimated_of_reported: Vec<(Uuid, Uuid, Option<i64>)> = slot::Entity::find()
        .select_only()
        .column(slot::Column::PromptId)
        .column(slot::Column::EngineId)
        .column_as(whole_sum(slot::Column::PriceEstimate), "estimate")
        .filter(slot::Column::Id.in_subquery(asked_in(month, project)))
        .filter(slot::Column::Id.in_subquery(reported()))
        .group_by(slot::Column::PromptId)
        .group_by(slot::Column::EngineId)
        .into_tuple()
        .all(conn)
        .await?;
    let charged: Vec<(Uuid, Uuid, i64, Option<i64>)> = answer::Entity::find()
        .select_only()
        .column(answer::Column::PromptId)
        .column(answer::Column::EngineId)
        .column_as(answer::Column::Id.count(), "samples")
        .column_as(answer_sum(answer::Column::ReportedCost), "reported")
        .filter(answer::Column::SlotId.in_subquery(asked_in(month, project)))
        .filter(answer::Column::ReportedCost.is_not_null())
        .group_by(answer::Column::PromptId)
        .group_by(answer::Column::EngineId)
        .into_tuple()
        .all(conn)
        .await?;
    let mut pairs: BTreeMap<Pair, PairSpend> = BTreeMap::new();
    for (prompt, engine, samples, estimate) in estimated {
        let pair = pairs.entry((prompt, engine)).or_default();
        pair.samples = whole(Some(samples));
        pair.estimate_micros = whole(estimate);
        pair.counted_micros = pair.estimate_micros;
    }
    for (prompt, engine, estimate) in estimated_of_reported {
        let pair = pairs.entry((prompt, engine)).or_default();
        pair.counted_micros = pair.counted_micros.saturating_sub(whole(estimate));
    }
    for (prompt, engine, samples, cost) in charged {
        let pair = pairs.entry((prompt, engine)).or_default();
        pair.reported_samples = whole(Some(samples));
        pair.reported_micros = whole(cost);
        pair.counted_micros = pair.counted_micros.saturating_add(pair.reported_micros);
    }
    Ok(pairs)
}

/// What the samples of a month count, every pair together.
pub(crate) fn counted(pairs: &BTreeMap<Pair, PairSpend>) -> u64 {
    pairs
        .values()
        .map(|pair| pair.counted_micros)
        .fold(0, u64::saturating_add)
}

/// The text of each of these prompts, by its id.
pub(crate) async fn prompt_texts(
    txn: &TenantTxn,
    ids: impl IntoIterator<Item = Uuid>,
) -> Result<BTreeMap<Uuid, String>, DbErr> {
    let rows: Vec<(Uuid, String)> = prompt::Entity::find()
        .select_only()
        .column(prompt::Column::Id)
        .column(prompt::Column::Text)
        .filter(prompt::Column::Id.is_in(ids))
        .order_by_asc(prompt::Column::Id)
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(rows.into_iter().collect())
}

fn whole(sum: Option<i64>) -> u64 {
    sum.and_then(|micros| u64::try_from(micros).ok())
        .unwrap_or(0)
}

/// The sum of a column of the slots as a whole number: Postgres sums big numbers as decimals.
fn whole_sum(column: slot::Column) -> SimpleExpr {
    Func::cast_as(Func::sum(Expr::col(column)), Alias::new("bigint")).into()
}

fn answer_sum(column: answer::Column) -> SimpleExpr {
    Func::cast_as(Func::sum(Expr::col(column)), Alias::new("bigint")).into()
}
