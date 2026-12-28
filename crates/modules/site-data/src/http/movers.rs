// SPDX-License-Identifier: Apache-2.0
//! The queries or pages that won or lost clicks between a range and the same number of days before, with the likely
//! reason of each move.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::brand::terms_of;
use super::open;
use super::search::{
    MeasuresView, brand_asked, chosen, range_asked, range_or_settled, refused, search_connections,
};
use crate::domain::days::Days;
use crate::domain::figures::{Compare, compared};
use crate::domain::movers::{Compared, FEWEST_CLICKS, Side, counts, reason_of, side_of};
use crate::store::search::{self, Brand, Filter, Group, QueryPage, Ranges};

/// The most groups a side holds.
const MOST_PER_SIDE: u64 = 100;
/// The groups read before they are split into sides.
const MOST_READ: u64 = 2_000;

/// What a person asks of the movers.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchMoversQuery {
    /// The first day of the later period, `YYYY-MM-DD`; with `to`. The last 28 settled days when both are left out.
    #[serde(default)]
    pub(crate) from: Option<String>,
    /// The last day of the later period.
    #[serde(default)]
    pub(crate) to: Option<String>,
    /// `query` or `page`.
    #[serde(default)]
    pub(crate) group: Option<String>,
    /// `previous` for the days just before, `year` for the same days 52 weeks earlier.
    #[serde(default)]
    pub(crate) compare: Option<String>,
    /// `all`, `brand` or `not_brand`.
    #[serde(default)]
    pub(crate) brand: Option<String>,
    /// The search engine of the source, such as `google` or `bing`.
    #[serde(default)]
    pub(crate) engine: Option<String>,
    /// The most rows of each side, up to 100.
    #[serde(default)]
    pub(crate) limit: Option<u64>,
}

/// A query or page that moved.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MoverView {
    pub(crate) key: String,
    pub(crate) after: MeasuresView,
    pub(crate) before: MeasuresView,
    /// Clicks after less clicks before.
    pub(crate) clicks_change: i64,
    /// `new`, `lost`, `other_page`, `position`, `demand`, `click_rate` or `unclear`: a guess.
    pub(crate) reason: String,
    /// For a query: the page with the most impressions in each period.
    pub(crate) top_page: Option<String>,
    pub(crate) top_page_before: Option<String>,
}

/// What moved between the two periods.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchMoversView {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) compare_from: String,
    pub(crate) compare_to: String,
    /// `query` or `page`.
    pub(crate) group: String,
    /// The most clicks won first.
    pub(crate) winners: Vec<MoverView>,
    /// The most clicks lost first.
    pub(crate) losers: Vec<MoverView>,
    /// Seen only in the later period.
    pub(crate) new: Vec<MoverView>,
    /// Seen only in the earlier period.
    pub(crate) lost: Vec<MoverView>,
}

struct Asked {
    range: Option<Days>,
    group: Group,
    compare: Compare,
    brand: Option<bool>,
    engine: Option<String>,
    limit: u64,
}

fn asked(query: &SearchMoversQuery) -> Result<Asked, Problem> {
    let group = chosen(
        query.group.as_deref(),
        &[("query", Group::Query), ("page", Group::Page)],
        Group::Query,
        "Group by query or page.",
    )?;
    let compare = chosen(
        query.compare.as_deref(),
        &[("previous", Compare::Previous), ("year", Compare::Year)],
        Compare::Previous,
        "Compare with previous or year.",
    )?;
    let limit = query.limit.unwrap_or(25);
    if !(1..=MOST_PER_SIDE).contains(&limit) {
        return Err(refused("invalid_limit", "A side holds 1 to 100 rows."));
    }
    Ok(Asked {
        range: range_asked(query.from.as_deref(), query.to.as_deref())?,
        group,
        compare,
        brand: brand_asked(query.brand.as_deref())?,
        engine: query.engine.clone(),
        limit,
    })
}

/// The impressions of a page and its address.
type Leader = (i64, String);

/// The page with the most impressions of each query in each period; the first page by address on a tie.
fn top_pages(pages: Vec<QueryPage>) -> BTreeMap<String, (Option<String>, Option<String>)> {
    let mut best: BTreeMap<String, (Leader, Leader)> = BTreeMap::new();
    for one in pages {
        let entry = best.entry(one.query).or_default();
        let after = (one.after, one.page.clone());
        let before = (one.before, one.page);
        let wins = |new: &(i64, String), kept: &(i64, String)| {
            new.0 > kept.0 || (new.0 == kept.0 && kept.0 > 0 && new.1 < kept.1)
        };
        if wins(&after, &entry.0) {
            entry.0 = after;
        }
        if wins(&before, &entry.1) {
            entry.1 = before;
        }
    }
    let named = |(impressions, page): (i64, String)| (impressions > 0).then_some(page);
    best.into_iter()
        .map(|(query, (after, before))| (query, (named(after), named(before))))
        .collect()
}

fn view_of(row: &Compared) -> MoverView {
    MoverView {
        key: row.key.clone(),
        after: MeasuresView::from(row.after),
        before: MeasuresView::from(row.before),
        clicks_change: row.after.clicks - row.before.clicks,
        reason: reason_of(row).name().to_owned(),
        top_page: row.top_page_after.clone(),
        top_page_before: row.top_page_before.clone(),
    }
}

/// List what won or lost clicks
///
/// Compares a range with the same number of days before it, or a year before, by query or by page. A row counts with
/// at least 5 clicks in one of the two periods. Each row has a likely reason, tried in this order: new, lost, another
/// page took the query, the position changed by 1 or more, the impressions changed by 30 percent or more, the click
/// rate changed by 30 percent or more.
#[utoipa::path(
    get,
    path = "/v1/projects/{projectId}/site-data/search/movers",
    operation_id = "listSearchMovers",
    params(("projectId" = Uuid, Path, description = "The project."), SearchMoversQuery),
    responses((status = 200, description = "Winners, losers, new and lost rows.", body = SearchMoversView))
)]
pub(crate) async fn list_search_movers(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
    Query(query): Query<SearchMoversQuery>,
) -> ApiResult<Json<SearchMoversView>> {
    let asked = asked(&query)?;
    let opened = open(&cx, &caller, project).await?;
    let brand = match asked.brand {
        Some(wanted) => Some(Brand {
            terms: terms_of(&cx, &opened).await?.terms,
            wanted,
        }),
        None => None,
    };
    let txn = cx.txn(&opened.scope).await?;
    let reading = search_connections(&txn, &opened, asked.engine.as_deref()).await?;
    let filter = Filter {
        project: opened.id(),
        connections: reading.iter().map(|row| row.id).collect(),
        brand,
        ..Filter::default()
    };
    let range = range_or_settled(&cx, &txn, asked.range, &filter.connections).await?;
    let before = compared(range, asked.compare);
    let ranges = Ranges {
        after: range,
        before: Some(before),
    };
    let moved =
        search::movers(&txn, &filter, asked.group, ranges, FEWEST_CLICKS, MOST_READ).await?;
    let pages = if asked.group == Group::Query {
        let queries: Vec<String> = moved.iter().map(|row| row.key.clone()).collect();
        top_pages(search::pages_of_queries(&txn, &filter, ranges, &queries).await?)
    } else {
        BTreeMap::new()
    };
    txn.rollback().await?;
    let mut sides: BTreeMap<Side, Vec<MoverView>> = BTreeMap::new();
    for grouped in moved {
        let (top_page_after, top_page_before) =
            pages.get(&grouped.key).cloned().unwrap_or_default();
        let row = Compared {
            key: grouped.key,
            before: grouped.before,
            after: grouped.after,
            top_page_before,
            top_page_after,
        };
        if let Some(side) = side_of(&row).filter(|_| counts(&row)) {
            sides.entry(side).or_default().push(view_of(&row));
        }
    }
    let limit = usize::try_from(asked.limit).unwrap_or(usize::MAX);
    let mut side = |which: Side, most_first: fn(&MoverView) -> i64| {
        let mut rows = sides.remove(&which).unwrap_or_default();
        rows.sort_by_key(|row| (most_first(row), row.key.clone()));
        rows.truncate(limit);
        rows
    };
    let group = if asked.group == Group::Page {
        "page"
    } else {
        "query"
    };
    Ok(Json(SearchMoversView {
        from: range.first.to_string(),
        to: range.last.to_string(),
        compare_from: before.first.to_string(),
        compare_to: before.last.to_string(),
        group: group.to_owned(),
        winners: side(Side::Winner, |row| -row.clicks_change),
        losers: side(Side::Loser, |row| row.clicks_change),
        new: side(Side::New, |row| -row.after.clicks),
        lost: side(Side::Lost, |row| -row.before.clicks),
    }))
}

pub(crate) fn list_movers_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_search_movers"))
        .description("List the queries or pages of a project that won or lost the most clicks between a range and the days before it, with the new and lost ones apart and a likely reason for each move: new, lost, another page took the query, position, demand or click rate.")
        .hints(ToolHints::reads())
}
