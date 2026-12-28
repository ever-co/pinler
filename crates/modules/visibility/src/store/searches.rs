// SPDX-License-Identifier: Apache-2.0
//! The searches behind the answers of a filter, from the day tables, and which engines show them.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, ExprTrait as _};
use sea_orm::{FromQueryResult, JoinType, QuerySelect};

use crate::store::browse::{of_days, to_slot};
use crate::store::figures::{Days, Filter, sum};
use crate::tables::answers::answer;
use crate::tables::days::day_search;
use crate::tables::kinds::SearchesState;

/// How often the answers of one prompt came with one search.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub(crate) struct SearchSum {
    pub(crate) prompt_id: Uuid,
    pub(crate) query_key: String,
    pub(crate) answers: i64,
    pub(crate) read: i64,
    pub(crate) naming_brand: i64,
}

/// The searches of a filter in a period, by prompt.
pub(crate) async fn searches_by_prompt(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
) -> Result<Vec<SearchSum>, DbErr> {
    day_search::Entity::find()
        .select_only()
        .column(day_search::Column::PromptId)
        .column(day_search::Column::QueryKey)
        .column_as(sum(day_search::Column::Answers), "answers")
        .column_as(sum(day_search::Column::AnswersRead), "read")
        .column_as(sum(day_search::Column::AnswersNamingBrand), "naming_brand")
        .filter(filter.of_searches(txn.scope().workspace().uuid(), project, days))
        .group_by(day_search::Column::PromptId)
        .group_by(day_search::Column::QueryKey)
        .into_model::<SearchSum>()
        .all(txn.conn())
        .await
}

/// How many answers of an engine show their searches, hide them, or come from an engine that has none.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub(crate) struct OfferSum {
    pub(crate) engine_id: Uuid,
    pub(crate) searches_state: SearchesState,
    pub(crate) answers: i64,
}

/// What the answers still kept say of their searches, by engine.
pub(crate) async fn searches_offered(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
) -> Result<Vec<OfferSum>, DbErr> {
    answer::Entity::find()
        .select_only()
        .column(answer::Column::EngineId)
        .column(answer::Column::SearchesState)
        .column_as(
            Expr::col((answer::Entity, answer::Column::Id)).count(),
            "answers",
        )
        .join(JoinType::LeftJoin, to_slot())
        .filter(answer::Column::ProjectId.eq(project))
        .filter(of_days(days))
        .filter(filter.of_answers(txn.scope().workspace().uuid(), project))
        .group_by(answer::Column::EngineId)
        .group_by(answer::Column::SearchesState)
        .into_model::<OfferSum>()
        .all(txn.conn())
        .await
}
