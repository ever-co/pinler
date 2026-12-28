// SPDX-License-Identifier: Apache-2.0
//! The cited pages of forums: those of sites that are communities, and those whose address only a forum has. Counted
//! from the answers still kept.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::extension::postgres::PgBinOper;
use sea_orm::sea_query::{Expr, ExprTrait as _};
use sea_orm::{Condition, FromQueryResult, QueryOrder, QuerySelect};

use super::channels::citations;
use super::figures::{Days, Filter};
use crate::domain::communities::SURELY;
use crate::tables::answers::{answer, citation};

/// How often the answers cite a page of a forum.
#[derive(Debug, Clone, PartialEq, Eq, FromQueryResult)]
pub(crate) struct ForumSum {
    pub(crate) domain: String,
    pub(crate) page_key: String,
    pub(crate) url: String,
    pub(crate) title: Option<String>,
    pub(crate) citations: i64,
    pub(crate) prompts: i64,
}

/// The cited pages of forums, the most cited first. `sites` are the domains that are communities.
pub(crate) async fn forum_pages(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
    sites: &[String],
    most: u64,
) -> Result<Vec<ForumSum>, DbErr> {
    let cited = Expr::col((citation::Entity, citation::Column::Id)).count();
    let key = Expr::col((citation::Entity, citation::Column::PageKey));
    citations(txn, project, filter, days)
        .column(citation::Column::Domain)
        .column(citation::Column::PageKey)
        .column_as(
            Expr::col((citation::Entity, citation::Column::Url)).min(),
            "url",
        )
        .column_as(
            Expr::col((citation::Entity, citation::Column::Title)).max(),
            "title",
        )
        .column_as(
            Expr::col((answer::Entity, answer::Column::PromptId)).count_distinct(),
            "prompts",
        )
        .filter(
            Condition::any()
                .add(citation::Column::Domain.is_in(sites.iter().cloned()))
                .add(key.binary(PgBinOper::Regex, Expr::val(SURELY))),
        )
        .group_by(citation::Column::Domain)
        .group_by(citation::Column::PageKey)
        .order_by_desc(cited)
        .order_by_asc(citation::Column::PageKey)
        .limit(most)
        .into_model::<ForumSum>()
        .all(txn.conn())
        .await
}

/// All citations of a filter.
pub(crate) async fn all_citations(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
) -> Result<i64, DbErr> {
    let all: Option<i64> = citations(txn, project, filter, days)
        .into_tuple()
        .one(txn.conn())
        .await?;
    Ok(all.unwrap_or(0))
}
