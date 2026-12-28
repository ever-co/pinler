// SPDX-License-Identifier: Apache-2.0
//! The answers that name competitors and leave the brand out, with the pages they cite; and the pages of tracked companies
//! the answers cite, by prompt.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{
    ExprTrait as _, IntoColumnRef as _, NullOrdering, Order, Query, SelectStatement,
};
use sea_orm::{FromQueryResult, JoinType, QueryOrder, QuerySelect};
use time::OffsetDateTime;

use crate::named::NAMING;
use crate::store::browse::{of_days, to_slot};
use crate::store::figures::{Days, Filter};
use crate::store::quotes::passage;
use crate::store::sources::below;
use crate::tables::answers::{answer, citation};
use crate::tables::judged::verdict;

/// An answer that names competitors and not the brand.
#[derive(Debug, Clone, FromQueryResult)]
pub(crate) struct Beside {
    pub(crate) id: Uuid,
    pub(crate) prompt_id: Uuid,
    pub(crate) received_at: OffsetDateTime,
}

/// Whether an answer names one of these companies.
fn naming(workspace: Uuid, project: Uuid, companies: &[Uuid]) -> SelectStatement {
    Query::select()
        .column(verdict::Column::AnswerId)
        .from(verdict::Entity)
        .and_where(verdict::Column::WorkspaceId.eq(workspace))
        .and_where(verdict::Column::ProjectId.eq(project))
        .and_where(
            Expr::col((verdict::Entity, verdict::Column::AnswerId))
                .equals((answer::Entity, answer::Column::Id)),
        )
        .and_where(verdict::Column::CompanyId.is_in(companies.iter().copied()))
        .and_where(verdict::Column::State.is_in(NAMING))
        .to_owned()
}

/// The latest answers of these days that name one of the competitors, leave the brand out and cite a page.
pub(crate) async fn answers_beside(
    txn: &TenantTxn,
    project: Uuid,
    brand: &[Uuid],
    competitors: &[Uuid],
    filter: &Filter,
    days: Days,
    most: u64,
) -> Result<Vec<Beside>, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let citing = Query::select()
        .column(citation::Column::AnswerId)
        .from(citation::Entity)
        .and_where(citation::Column::WorkspaceId.eq(workspace))
        .and_where(citation::Column::ProjectId.eq(project))
        .and_where(
            Expr::col((citation::Entity, citation::Column::AnswerId))
                .equals((answer::Entity, answer::Column::Id)),
        )
        .to_owned();
    answer::Entity::find()
        .select_only()
        .columns([
            answer::Column::Id,
            answer::Column::PromptId,
            answer::Column::ReceivedAt,
        ])
        .join(JoinType::LeftJoin, to_slot())
        .filter(answer::Column::WorkspaceId.eq(workspace))
        .filter(answer::Column::ProjectId.eq(project))
        .filter(of_days(days))
        .filter(filter.of_answers(workspace, project))
        .filter(Expr::exists(naming(workspace, project, competitors)))
        .filter(Expr::exists(naming(workspace, project, brand)).not())
        .filter(Expr::exists(citing))
        .order_by_desc(answer::Column::ReceivedAt)
        .order_by_desc(answer::Column::Id)
        .limit(most)
        .into_model::<Beside>()
        .all(txn.conn())
        .await
}

/// A company an answer names, with the passage that does.
#[derive(Debug, Clone, FromQueryResult)]
pub(crate) struct Naming {
    pub(crate) answer_id: Uuid,
    pub(crate) company_id: Uuid,
    pub(crate) passage: Option<String>,
}

/// Which of these companies each of these answers names, the one named first first.
pub(crate) async fn named_in(
    txn: &TenantTxn,
    answers: &[Uuid],
    companies: &[Uuid],
) -> Result<Vec<Naming>, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let first = (verdict::Entity, verdict::Column::FirstOffset).into_column_ref();
    verdict::Entity::find()
        .select_only()
        .columns([verdict::Column::AnswerId, verdict::Column::CompanyId])
        .expr_as(passage(), "passage")
        .join(
            JoinType::InnerJoin,
            verdict::Entity::belongs_to(answer::Entity)
                .from(verdict::Column::AnswerId)
                .to(answer::Column::Id)
                .into(),
        )
        .filter(verdict::Column::WorkspaceId.eq(workspace))
        .filter(answer::Column::WorkspaceId.eq(workspace))
        .filter(verdict::Column::AnswerId.is_in(answers.iter().copied()))
        .filter(verdict::Column::CompanyId.is_in(companies.iter().copied()))
        .filter(verdict::Column::State.is_in(NAMING))
        .order_by_with_nulls(Expr::col(first), Order::Asc, NullOrdering::Last)
        .order_by_asc(verdict::Column::CompanyId)
        .into_model::<Naming>()
        .all(txn.conn())
        .await
}

/// A page an answer cites.
#[derive(Debug, Clone, FromQueryResult)]
pub(crate) struct Link {
    pub(crate) answer_id: Uuid,
    pub(crate) page_key: String,
    pub(crate) url: String,
    pub(crate) domain: String,
}

/// The pages these answers cite, in the order of each answer.
pub(crate) async fn links_of(txn: &TenantTxn, answers: &[Uuid]) -> Result<Vec<Link>, DbErr> {
    citation::Entity::find()
        .select_only()
        .columns([
            citation::Column::AnswerId,
            citation::Column::PageKey,
            citation::Column::Url,
            citation::Column::Domain,
        ])
        .filter(citation::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(citation::Column::AnswerId.is_in(answers.iter().copied()))
        .order_by_asc(citation::Column::Position)
        .into_model::<Link>()
        .all(txn.conn())
        .await
}

/// In how many answers to a prompt a page is cited.
#[derive(Debug, Clone, FromQueryResult)]
pub(crate) struct CitedFor {
    pub(crate) page_key: String,
    pub(crate) url: String,
    pub(crate) domain: String,
    pub(crate) prompt_id: Uuid,
    pub(crate) answers: i64,
}

/// The pages of these domains that the answers of these days cite, by prompt.
pub(crate) async fn cited_for(
    txn: &TenantTxn,
    project: Uuid,
    domains: &[String],
    days: Days,
) -> Result<Vec<CitedFor>, DbErr> {
    if domains.is_empty() {
        return Ok(Vec::new());
    }
    let workspace = txn.scope().workspace().uuid();
    citation::Entity::find()
        .select_only()
        .columns([citation::Column::PageKey, citation::Column::Domain])
        .column_as(
            Expr::col((citation::Entity, citation::Column::Url)).min(),
            "url",
        )
        .column(answer::Column::PromptId)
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
        .filter(citation::Column::WorkspaceId.eq(workspace))
        .filter(answer::Column::WorkspaceId.eq(workspace))
        .filter(citation::Column::ProjectId.eq(project))
        .filter(below(domains))
        .filter(of_days(days))
        .group_by(citation::Column::PageKey)
        .group_by(citation::Column::Domain)
        .group_by(answer::Column::PromptId)
        .into_model::<CitedFor>()
        .all(txn.conn())
        .await
}
