// SPDX-License-Identifier: Apache-2.0
//! Where the keywords of several projects stood, over spans of time. The database counts, so an answer costs one query
//! whatever the number of projects, spans and keywords.

use std::collections::HashMap;

use ever_pinler_core::contract::Call;
use ever_pinler_core::span::Span;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::{MAX_IDS, ProjectId, Projects};
use ever_pinler_research_data_api::{ProjectRanks, RankCounts, RankSpansAsked};
use sea_orm::sea_query::{
    Alias, Asterisk, Expr, ExprTrait as _, Func, IntoColumnRef as _, Query, SelectStatement,
};
use sea_orm::{
    ColumnTrait as _, ConnectionTrait as _, QueryFilter as _, QueryOrder as _, QuerySelect as _,
    QueryTrait as _,
};
use uuid::Uuid;

use super::StoredResearch;
use crate::figures::{self, first_readings_of};
use crate::service::Done;
use crate::tables::rank_point::{self, Standing};

/// What a reading must say to count: where the keyword stood, or that it was not there.
const TELLING: [Standing; 3] = [
    Standing::Ranked,
    Standing::OutsideObserved,
    Standing::EmptyResults,
];

/// The first position of each group, and of what lies below the last one.
const GROUPS: [i32; 6] = [1, 4, 11, 21, 51, 101];

/// The names of what a query makes: the place of a span, the group of a position, and how many.
const SPAN: &str = "span";
const GROUP: &str = "position_group";
const COUNT: &str = "keywords";

pub(super) async fn over_spans(
    data: &StoredResearch,
    call: &Call,
    asked: RankSpansAsked,
) -> Done<Vec<ProjectRanks>> {
    let whole = asked.check()?;
    let projects: Vec<Uuid> = asked.projects.iter().map(|project| project.0).collect();
    let txn = caught_up(data, call, &projects).await?;
    let counted = counted(&txn, &projects, &asked.spans, whole).await?;
    txn.commit().await?;
    let mut found: HashMap<Uuid, Vec<Option<RankCounts>>> = HashMap::new();
    for (project, span, group, keywords) in counted {
        let spans = found
            .entry(project)
            .or_insert_with(|| vec![None; asked.spans.len()]);
        let place = usize::try_from(span - 1).ok();
        if let Some(counts) = place.and_then(|place| spans.get_mut(place)) {
            let keywords = u32::try_from(keywords).unwrap_or(u32::MAX);
            *group_of(counts.get_or_insert_default(), group) += keywords;
        }
    }
    let ranks = asked.projects.into_iter().filter_map(|project| {
        let spans = found.remove(&project.0)?;
        Some(ProjectRanks { project, spans })
    });
    Ok(ranks.collect())
}

/// A transaction in the workspace of the call, with the rows of every completed run of these projects made. When none
/// is missing, which is the rule, that is one query for all of them.
async fn caught_up(data: &StoredResearch, call: &Call, projects: &[Uuid]) -> Done<TenantTxn> {
    let scope = call.scope()?;
    let txn = data.txn(&scope).await?;
    let behind = figures::behind(&txn, projects).await?;
    if behind.is_empty() {
        return Ok(txn);
    }
    txn.commit().await?;
    let service = data.0.service::<dyn Projects>(&scope).await?;
    let mut found = Vec::new();
    for some in behind.chunks(MAX_IDS) {
        let ids = some.iter().copied().map(ProjectId).collect();
        found.extend(service.find_in_any_workspace(call, ids).await?);
    }
    let txn = data.txn(&scope).await?;
    for project in &found {
        data.count(&txn, project).await?;
    }
    Ok(txn)
}

/// A project, the place of a span from 1, the group of a position from 1 or nothing without one, and how many keywords.
type Counted = (Uuid, i32, Option<i32>, i64);

async fn counted(
    txn: &TenantTxn,
    projects: &[Uuid],
    spans: &[Span],
    whole: Span,
) -> Result<Vec<Counted>, DbErr> {
    let project = rank_point::Column::ProjectId;
    let (span, group) = (Alias::new(SPAN), Alias::new(GROUP));
    let of_rank = Func::cust(Alias::new("width_bucket")).arg(Expr::col(rank_point::Column::Rank));
    let query = Query::select()
        .column(project)
        .column(span.clone())
        .expr_as(of_rank.arg(GROUPS.to_vec()), group.clone())
        .expr_as(Expr::col(Asterisk).count(), Alias::new(COUNT))
        .from_subquery(newest(txn, projects, spans, whole), Alias::new("newest"))
        .group_by_col(project)
        .group_by_col(span)
        .group_by_col(group)
        .to_owned();
    let rows = txn.conn().query_all(&query).await?;
    rows.iter()
        .map(sea_orm::QueryResult::try_get_many_by_index)
        .collect()
}

/// The newest telling reading of each keyword in each span. The same keyword of another supplier or series is another
/// one, as on the overview of the runs.
fn newest(txn: &TenantTxn, projects: &[Uuid], spans: &[Span], whole: Span) -> SelectStatement {
    use rank_point::Column as P;
    let columns = [
        P::WorkspaceId,
        P::ProjectId,
        P::CaptureKey,
        P::RunCreatedAt,
        P::RunId,
    ];
    let starts: Vec<_> = spans.iter().map(|span| span.from).collect();
    let place = Func::cust(Alias::new("width_bucket")).arg(Expr::col(P::MeasuredAt));
    let span = || Expr::col(Alias::new(SPAN));
    let of_table = |column: P| column.as_column_ref().into_column_ref();
    first_readings_of(txn, rank_point::Entity, projects, columns)
        .select_only()
        .column(P::ProjectId)
        .column_as(Expr::from(place.arg(starts)), SPAN)
        .column(P::Rank)
        .filter(P::MeasuredAt.gte(whole.from))
        .filter(P::MeasuredAt.lt(whole.until))
        .filter(P::Standing.is_in(TELLING))
        .distinct_on([
            of_table(P::ProjectId),
            Alias::new(SPAN).into_column_ref(),
            of_table(P::ProviderId),
            of_table(P::Series),
            of_table(P::Keyword),
        ])
        .order_by_asc(P::ProjectId)
        .order_by_asc(span())
        .order_by_asc(P::ProviderId)
        .order_by_asc(P::Series)
        .order_by_asc(P::Keyword)
        .order_by_desc(P::MeasuredAt)
        .order_by_desc(P::RunCreatedAt)
        .order_by_desc(P::RunId)
        .order_by_asc(P::Position)
        .into_query()
}

const fn group_of(counts: &mut RankCounts, group: Option<i32>) -> &mut u32 {
    match group {
        Some(1) => &mut counts.top3,
        Some(2) => &mut counts.top10,
        Some(3) => &mut counts.top20,
        Some(4) => &mut counts.top50,
        Some(5) => &mut counts.top100,
        _ => &mut counts.not_found,
    }
}
