// SPDX-License-Identifier: Apache-2.0
//! The citations of a filter beside the companies their answers name, and the way from an engine to the pages of a
//! domain. Both read the answers still kept.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, ExprTrait as _};
use sea_orm::{FromQueryResult, JoinType, QueryOrder, QuerySelect, RelationDef, Select};

use crate::store::browse::{of_days, to_slot};
use crate::store::figures::{Days, Filter};
use crate::tables::answers::{answer, citation};
use crate::tables::judged::verdict;
use crate::tables::kinds::MentionState;

/// How many citations of a domain stand in answers that name a company, or in any answer.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub(crate) struct NamedSum {
    pub(crate) domain: String,
    pub(crate) company_id: Option<Uuid>,
    pub(crate) citations: i64,
}

/// How often an engine cites a page.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub(crate) struct StepSum {
    pub(crate) engine_id: Uuid,
    pub(crate) page_key: String,
    pub(crate) url: String,
    pub(crate) title: Option<String>,
    pub(crate) citations: i64,
}

pub(super) fn citations(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
) -> Select<citation::Entity> {
    let workspace = txn.scope().workspace().uuid();
    citation::Entity::find()
        .select_only()
        .column_as(
            Expr::col((citation::Entity, citation::Column::Id)).count(),
            "citations",
        )
        .join(
            JoinType::InnerJoin,
            citation::Entity::belongs_to(answer::Entity)
                .from(citation::Column::AnswerId)
                .to(answer::Column::Id)
                .into(),
        )
        .join(JoinType::LeftJoin, to_slot())
        .filter(citation::Column::WorkspaceId.eq(workspace))
        .filter(citation::Column::ProjectId.eq(project))
        .filter(of_days(days))
        .filter(filter.of_answers(workspace, project))
}

/// To the companies the answer names; a mention no judge has ruled on counts, as in every figure.
fn to_named() -> RelationDef {
    answer::Entity::belongs_to(verdict::Entity)
        .from(answer::Column::Id)
        .to(verdict::Column::AnswerId)
        .on_condition(|_, verdicts| {
            Expr::col((verdicts, verdict::Column::State))
                .is_in([MentionState::Named, MentionState::Unjudged])
                .into()
        })
        .into()
}

/// The citations of each domain: in all answers, without a company, and in those that name each company.
pub(crate) async fn citations_by_named(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
) -> Result<Vec<NamedSum>, DbErr> {
    let mut found = citations(txn, project, filter, days)
        .column(citation::Column::Domain)
        .column_as(Expr::value(None::<Uuid>), "company_id")
        .group_by(citation::Column::Domain)
        .into_model::<NamedSum>()
        .all(txn.conn())
        .await?;
    let named = citations(txn, project, filter, days)
        .column(citation::Column::Domain)
        .column_as(
            Expr::col((verdict::Entity, verdict::Column::CompanyId)),
            "company_id",
        )
        .join(JoinType::InnerJoin, to_named())
        .group_by(citation::Column::Domain)
        .group_by(verdict::Column::CompanyId)
        .into_model::<NamedSum>()
        .all(txn.conn())
        .await?;
    found.extend(named);
    Ok(found)
}

/// The pages of a domain by the engine that cites them, the most cited first.
pub(crate) async fn steps_to(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
    domain: &str,
    most: u64,
) -> Result<Vec<StepSum>, DbErr> {
    let cited = Expr::col((citation::Entity, citation::Column::Id)).count();
    citations(txn, project, filter, days)
        .column_as(
            Expr::col((answer::Entity, answer::Column::EngineId)),
            "engine_id",
        )
        .column(citation::Column::PageKey)
        .column_as(
            Expr::col((citation::Entity, citation::Column::Url)).min(),
            "url",
        )
        .column_as(
            Expr::col((citation::Entity, citation::Column::Title)).max(),
            "title",
        )
        .filter(citation::Column::Domain.eq(domain))
        .group_by(answer::Column::EngineId)
        .group_by(citation::Column::PageKey)
        .order_by_desc(cited)
        .order_by_asc(citation::Column::PageKey)
        .limit(most)
        .into_model::<StepSum>()
        .all(txn.conn())
        .await
}
