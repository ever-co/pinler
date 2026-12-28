// SPDX-License-Identifier: Apache-2.0
//! The pages that only one of two periods cites.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{
    Asterisk, CaseStatement, Expr, ExprTrait as _, Func, Order, Query, WindowStatement,
};
use sea_orm::{FromQueryResult, JoinType, QueryOrder, QuerySelect, QueryTrait as _, Select};

use super::browse::{due, of_days, to_slot};
use super::figures::{Days, Filter};
use super::sources::PageSum;
use crate::domain::changes::COUNTS;
use crate::tables::answers::{answer, citation};

/// The citations of a filter in a period.
fn cited(workspace: Uuid, project: Uuid, filter: &Filter, days: Days) -> Select<citation::Entity> {
    citation::Entity::find()
        .select_only()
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

/// The pages of one side of a comparison: the most cited ones, and how many there are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Moved {
    pub(crate) pages: Vec<PageSum>,
    pub(crate) all: u64,
}

/// A page that one of the two periods has and the other has not, before its address and title are read.
#[derive(Debug, FromQueryResult)]
struct Counted {
    page_key: String,
    /// Only the earlier period has it.
    gone: bool,
    /// How many pages are on the same side.
    side: i64,
}

/// The pages at least two answers of a period cite and none of the period right before, and those of the period before
/// that no answer cites now, each the most cited first, among the answers still kept.
///
/// The citations of both periods are read once and added up by page; a project cites tens of thousands of pages, most of
/// them once. What a page is called is read for the few that are shown.
pub(crate) async fn pages_moved(
    txn: &TenantTxn,
    project: Uuid,
    filter: &Filter,
    days: Days,
    earlier: Days,
    most: u64,
) -> Result<(Moved, Moved), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let both = Days {
        from: earlier.from,
        to: days.to,
    };
    let all = Expr::col((citation::Entity, citation::Column::Id)).count();
    let starts = days.from.midnight().assume_utc();
    let is_now = CaseStatement::new().case(Expr::expr(due()).gte(starts), 1);
    let now = Expr::expr(is_now).count();
    let counted = cited(workspace, project, filter, both)
        .column(citation::Column::PageKey)
        .column_as(all.clone(), "citations")
        .column_as(now.clone().eq(0), "gone")
        .group_by(citation::Column::PageKey)
        .having(all.clone().gte(COUNTS))
        .having(now.clone().eq(0).or(now.eq(all.clone())))
        .into_query();
    let by_citations = WindowStatement::partition_by("gone")
        .order_by("citations", Order::Desc)
        .order_by("page_key", Order::Asc)
        .to_owned();
    let placed = Query::select()
        .columns(["page_key", "gone"])
        .expr_window_as(
            Expr::col(Asterisk).count(),
            WindowStatement::partition_by("gone"),
            "side",
        )
        .expr_window_as(Func::cust("row_number"), by_citations, "place")
        .from_subquery(counted, "counted")
        .to_owned();
    let shown = Query::select()
        .columns(["page_key", "gone", "side"])
        .from_subquery(placed, "placed")
        .and_where(Expr::col("place").lte(most))
        .to_owned();
    let mut found = Vec::new();
    for row in txn.conn().query_all(&shown).await? {
        found.push(Counted::from_query_result(&row, "")?);
    }
    let (gone, new): (Vec<Counted>, Vec<Counted>) = found.into_iter().partition(|one| one.gone);
    let side = async |these: Vec<Counted>, days: Days| -> Result<Moved, DbErr> {
        let Some(first) = these.first() else {
            return Ok(Moved::default());
        };
        Ok(Moved {
            all: u64::try_from(first.side).unwrap_or_default(),
            pages: cited(workspace, project, filter, days)
                .filter(citation::Column::PageKey.is_in(these.into_iter().map(|one| one.page_key)))
                .column(citation::Column::PageKey)
                .column_as(
                    Expr::col((citation::Entity, citation::Column::Url)).min(),
                    "url",
                )
                .column_as(
                    Expr::col((citation::Entity, citation::Column::Title)).max(),
                    "title",
                )
                .column_as(all.clone(), "citations")
                .column_as(
                    Expr::col((answer::Entity, answer::Column::PromptId)).count_distinct(),
                    "prompts",
                )
                .group_by(citation::Column::PageKey)
                .order_by_desc(all.clone())
                .order_by_asc(citation::Column::PageKey)
                .into_model()
                .all(txn.conn())
                .await?,
        })
    };
    Ok((side(new, days).await?, side(gone, earlier).await?))
}
