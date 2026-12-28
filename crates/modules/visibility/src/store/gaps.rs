// SPDX-License-Identifier: Apache-2.0
//! What the answers of each prompt cite, counted from the day tables, for the prompts that never lead to the brand.

use std::collections::BTreeMap;

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, ExprTrait as _};
use sea_orm::{FromQueryResult, JoinType, QuerySelect};

use crate::store::browse::{of_days, to_slot};
use crate::store::figures::{Days, Filter, sum};
use crate::tables::answers::{answer, citation};
use crate::tables::days::day_domain;

/// What the answers of one prompt cite of one domain.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub(crate) struct PromptDomain {
    pub(crate) prompt_id: Uuid,
    pub(crate) domain: String,
    pub(crate) citations: i64,
    pub(crate) answers: i64,
}

/// The domains the answers of each prompt cite in a period.
pub(crate) async fn domains_by_prompt(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
) -> Result<Vec<PromptDomain>, DbErr> {
    day_domain::Entity::find()
        .select_only()
        .column(day_domain::Column::PromptId)
        .column(day_domain::Column::Domain)
        .column_as(sum(day_domain::Column::Citations), "citations")
        .column_as(sum(day_domain::Column::Answers), "answers")
        .filter(filter.of_domains(txn.scope().workspace().uuid(), project, days))
        .group_by(day_domain::Column::PromptId)
        .group_by(day_domain::Column::Domain)
        .into_model::<PromptDomain>()
        .all(txn.conn())
        .await
}

#[derive(Debug, FromQueryResult)]
struct Citing {
    prompt_id: Uuid,
    answers: i64,
}

/// How many answers of each of these prompts cite one of these domains, among the answers still kept.
pub(crate) async fn answers_citing_by_prompt(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
    prompts: &[Uuid],
    domains: &[String],
) -> Result<BTreeMap<Uuid, i64>, DbErr> {
    if prompts.is_empty() || domains.is_empty() {
        return Ok(BTreeMap::new());
    }
    let found = citation::Entity::find()
        .select_only()
        .column_as(
            Expr::col((answer::Entity, answer::Column::PromptId)),
            "prompt_id",
        )
        .column_as(
            Expr::col((citation::Entity, citation::Column::AnswerId)).count_distinct(),
            "answers",
        )
        .join(
            JoinType::InnerJoin,
            citation::Entity::belongs_to(answer::Entity)
                .from(citation::Column::AnswerId)
                .to(answer::Column::Id)
                .into(),
        )
        .join(JoinType::LeftJoin, to_slot())
        .filter(citation::Column::ProjectId.eq(project))
        .filter(citation::Column::Domain.is_in(domains.iter().cloned()))
        .filter(answer::Column::PromptId.is_in(prompts.iter().copied()))
        .filter(of_days(days))
        .filter(filter.of_answers(txn.scope().workspace().uuid(), project))
        .group_by(answer::Column::PromptId)
        .into_model::<Citing>()
        .all(txn.conn())
        .await?;
    Ok(found
        .into_iter()
        .map(|one| (one.prompt_id, one.answers))
        .collect())
}
