// SPDX-License-Identifier: Apache-2.0
//! What to do next, from the search rows of the last 28 settled days: queries almost on the first page, rows with a
//! low click rate, queries two pages share, pages losing clicks, new queries and pages decaying over three periods.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote};
use ever_pinler_site_source_api::Day;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::brand::terms_in;
use super::search::{MeasuresView, chosen, range_or_settled, refused, search_connections};
use super::{Opened, open};
use crate::domain::days::Days;
use crate::domain::figures::{Compare, Sums, compared};
use crate::domain::opportunities::{
    Curve, Kind, LOSING_CLICKS, OWN_CURVE_DAYS, almost_there, decaying, losing_clicks,
    low_click_rate, new_query, sharing_pages, switches,
};
use crate::store::connections::day_counts;
use crate::store::opportunities::{
    Least, by_position, daily_pages, first_seen, page_periods, reaching,
};
use crate::store::search::{Brand, Filter, Group, Grouped, Ranges, pages_of_queries};
use crate::tables::kinds::Data;

/// The most rows of each kind.
const MOST_PER_KIND: u64 = 100;
/// The fewest impressions of any query that can make a kind.
const FEWEST_IMPRESSIONS: i64 = 20;

const KINDS: [Kind; 6] = [
    Kind::AlmostThere,
    Kind::LowClickRate,
    Kind::TwoPages,
    Kind::LosingClicks,
    Kind::NewQuery,
    Kind::Decaying,
];

/// What a person asks of the opportunities.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchOpportunitiesQuery {
    /// One kind only: `almost_there`, `low_click_rate`, `two_pages`, `losing_clicks`, `new_query` or `decaying`.
    #[serde(default)]
    pub(crate) kind: Option<String>,
    /// The search engine of the source, such as `google` or `bing`.
    #[serde(default)]
    pub(crate) engine: Option<String>,
    /// The most rows of each kind, up to 100.
    #[serde(default)]
    pub(crate) limit: Option<u64>,
}

/// A page that shares the impressions of a query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SharingPageView {
    pub(crate) page: String,
    pub(crate) impressions: i64,
}

/// One thing to do.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OpportunityView {
    /// The query, for the kinds about queries and a low click rate of a query.
    pub(crate) query: Option<String>,
    /// The page, for the kinds about pages and a low click rate of a page.
    pub(crate) page: Option<String>,
    /// The measures over the 28 days.
    pub(crate) measures: MeasuresView,
    /// The clicks it could gain, where they can be worked out.
    pub(crate) gain: Option<i64>,
    /// Two pages: the pages that share the query.
    pub(crate) pages: Vec<SharingPageView>,
    /// Two pages: the days on which the page with the most impressions changed.
    pub(crate) switches: Option<u32>,
    /// Losing clicks: the clicks of the 28 days before.
    pub(crate) clicks_before: Option<i64>,
    /// Decaying: the clicks of the four periods of 28 days, the oldest first.
    pub(crate) periods: Vec<i64>,
}

/// The rows of one kind.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OpportunityKindView {
    /// `almost_there`, `low_click_rate`, `two_pages`, `losing_clicks`, `new_query` or `decaying`.
    pub(crate) kind: String,
    pub(crate) advice: String,
    /// The rows of the kind in all, before the limit.
    pub(crate) total: u64,
    pub(crate) rows: Vec<OpportunityView>,
}

/// What to do next.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchOpportunitiesView {
    pub(crate) from: String,
    pub(crate) to: String,
    /// The expected click rate by position: `starting` for the public table, `own` for the project's own rates once
    /// each of its first ten positions had 1,000 impressions in the 90 settled days that end the range.
    pub(crate) curve: String,
    /// Where a row can be sent: `actions` and `keywords` when research is there, `content` when the content plan is.
    /// A screen shows a button only for these.
    pub(crate) send_to: Vec<String>,
    pub(crate) kinds: Vec<OpportunityKindView>,
}

const CHOOSE_KIND: &str =
    "Choose almost_there, low_click_rate, two_pages, losing_clicks, new_query or decaying.";

fn kind_asked(kind: Option<&str>) -> Result<Option<Kind>, Problem> {
    let mut choices: Vec<(&str, Option<Kind>)> = KINDS
        .iter()
        .map(|kind| (kind.name(), Some(*kind)))
        .collect();
    choices.push(("all", None));
    chosen(kind, &choices, None, CHOOSE_KIND)
}

/// The kind of this name.
pub(super) fn kind_of(name: &str) -> Result<Kind, Problem> {
    let found = KINDS.into_iter().find(|kind| kind.name() == name);
    found.ok_or_else(|| refused("invalid_kind", CHOOSE_KIND))
}

fn row(measures: Sums) -> OpportunityView {
    OpportunityView {
        query: None,
        page: None,
        measures: MeasuresView::from(measures),
        gain: None,
        pages: Vec::new(),
        switches: None,
        clicks_before: None,
        periods: Vec::new(),
    }
}

/// Rows with their weight. They are shown the heaviest first, then by query and page.
type Weighed = Vec<(i64, OpportunityView)>;

fn almost_rows(queries: &[Grouped], curve: &Curve) -> Weighed {
    let found = queries.iter().filter_map(|query| {
        let gain = almost_there(query.after, curve)?;
        let view = OpportunityView {
            query: Some(query.key.clone()),
            gain: Some(gain),
            ..row(query.after)
        };
        Some((gain, view))
    });
    found.collect()
}

fn low_rate_rows(queries: &[Grouped], pages: &[Grouped], curve: &Curve) -> Weighed {
    let of = |grouped: &Grouped, is_query: bool| {
        let gain = low_click_rate(grouped.after, curve)?;
        let key = Some(grouped.key.clone());
        let (query, page) = if is_query { (key, None) } else { (None, key) };
        let view = OpportunityView {
            query,
            page,
            gain: Some(gain),
            ..row(grouped.after)
        };
        Some((gain, view))
    };
    let from_queries = queries.iter().filter_map(|query| of(query, true));
    let from_pages = pages.iter().filter_map(|page| of(page, false));
    from_queries.chain(from_pages).collect()
}

/// The queries two or more pages share, with the days their leader changed.
async fn two_pages_rows(
    txn: &TenantTxn,
    filter: &Filter,
    range: Days,
    queries: &[Grouped],
) -> Result<Weighed, DbErr> {
    let only = Ranges {
        after: range,
        before: None,
    };
    let keys: Vec<String> = queries.iter().map(|query| query.key.clone()).collect();
    let mut pages: BTreeMap<String, Vec<(String, Sums)>> = BTreeMap::new();
    for one in pages_of_queries(txn, filter, only, &keys).await? {
        let impressions = Sums {
            impressions: one.after,
            ..Sums::default()
        };
        pages
            .entry(one.query)
            .or_default()
            .push((one.page, impressions));
    }
    let mut shared: Vec<(&Grouped, Vec<SharingPageView>)> = Vec::new();
    for query in queries {
        let of_query = pages.get(&query.key).map_or(&[][..], Vec::as_slice);
        let sharing = sharing_pages(query.after, of_query);
        let views = of_query
            .iter()
            .filter(|(page, _)| sharing.contains(&page.as_str()));
        let mut views: Vec<SharingPageView> = views
            .map(|(page, sums)| SharingPageView {
                page: page.clone(),
                impressions: sums.impressions,
            })
            .collect();
        views.sort_by_key(|view| (-view.impressions, view.page.clone()));
        if !views.is_empty() {
            shared.push((query, views));
        }
    }
    let shared_keys: Vec<String> = shared.iter().map(|(query, _)| query.key.clone()).collect();
    let mut by_day: BTreeMap<String, Vec<(Day, String, i64)>> = BTreeMap::new();
    for one in daily_pages(txn, filter, range, &shared_keys).await? {
        by_day
            .entry(one.query)
            .or_default()
            .push((one.day, one.page, one.impressions));
    }
    let rows = shared.into_iter().map(|(query, views)| {
        let days = by_day.get(&query.key).map_or(&[][..], Vec::as_slice);
        let borrowed: Vec<(Day, &str, i64)> = days
            .iter()
            .map(|(day, page, impressions)| (*day, page.as_str(), *impressions))
            .collect();
        let view = OpportunityView {
            query: Some(query.key.clone()),
            pages: views,
            switches: Some(switches(&borrowed)),
            ..row(query.after)
        };
        (query.after.impressions, view)
    });
    Ok(rows.collect())
}

fn losing_rows(pages: &[Grouped]) -> Weighed {
    let found = pages.iter().filter_map(|page| {
        let lost = losing_clicks(page.before.clicks, page.after.clicks)?;
        let view = OpportunityView {
            page: Some(page.key.clone()),
            clicks_before: Some(page.before.clicks),
            ..row(page.after)
        };
        Some((lost, view))
    });
    found.collect()
}

/// The queries first seen in the range, when the project kept days from before it.
async fn new_rows(
    txn: &TenantTxn,
    filter: &Filter,
    range: Days,
    queries: &[Grouped],
) -> Result<Weighed, DbErr> {
    let mut oldest: Option<Day> = None;
    for connection in &filter.connections {
        let counts = day_counts(txn, *connection, Data::Search).await?;
        oldest = match (oldest, counts.oldest) {
            (Some(known), Some(found)) => Some(known.min(found)),
            (known, found) => known.or(found),
        };
    }
    if oldest.is_none_or(|day| day >= range.first) {
        return Ok(Vec::new());
    }
    let keys: Vec<String> = queries.iter().map(|query| query.key.clone()).collect();
    let seen = first_seen(txn, filter, &keys).await?;
    let found = queries.iter().filter_map(|query| {
        let before = seen.get(&query.key).is_some_and(|day| *day < range.first);
        let view = OpportunityView {
            query: Some(query.key.clone()),
            ..row(query.after)
        };
        new_query(query.after, before).then_some((query.after.impressions, view))
    });
    Ok(found.collect())
}

/// The pages whose clicks fell in each of the last three periods of 28 days.
async fn decaying_rows(txn: &TenantTxn, filter: &Filter, range: Days) -> Result<Weighed, DbErr> {
    let third = compared(range, Compare::Previous);
    let second = compared(third, Compare::Previous);
    let first = compared(second, Compare::Previous);
    let periods = page_periods(txn, filter, [first, second, third, range]).await?;
    let found = periods
        .into_iter()
        .filter(|(_, clicks)| decaying(*clicks))
        .map(|(page, clicks)| {
            let last = Sums {
                clicks: clicks[3],
                ..Sums::default()
            };
            let view = OpportunityView {
                page: Some(page),
                periods: clicks.to_vec(),
                ..row(last)
            };
            (clicks[0] - clicks[3], view)
        });
    Ok(found.collect())
}

fn kind_view(kind: Kind, mut weighed: Weighed, limit: u64) -> OpportunityKindView {
    let named = |view: &OpportunityView| (view.query.clone(), view.page.clone());
    weighed.sort_by(|one, other| {
        let heavier = other.0.cmp(&one.0);
        heavier.then_with(|| named(&one.1).cmp(&named(&other.1)))
    });
    let total = u64::try_from(weighed.len()).unwrap_or(u64::MAX);
    let kept = usize::try_from(limit).unwrap_or(usize::MAX);
    OpportunityKindView {
        kind: kind.name().to_owned(),
        advice: kind.advice().to_owned(),
        total,
        rows: weighed
            .into_iter()
            .take(kept)
            .map(|(_, view)| view)
            .collect(),
    }
}

/// List what to do next
///
/// Six kinds of rows over the last 28 settled days, each with its numbers, the clicks it could gain where they can be
/// worked out, and advice: queries almost on the first page (positions 4 to 20, at least 50 impressions), rows whose
/// click rate is under half the rate expected at their position (at least 200 impressions), queries whose impressions
/// two or more pages share, pages that kept at most 70 percent of at least 20 clicks, queries first seen in the range,
/// and pages whose clicks fell in each of the last three periods.
#[utoipa::path(
    get,
    path = "/v1/projects/{projectId}/site-data/search/opportunities",
    operation_id = "listSearchOpportunities",
    params(("projectId" = Uuid, Path, description = "The project."), SearchOpportunitiesQuery),
    responses((status = 200, description = "The rows of each kind.", body = SearchOpportunitiesView))
)]
pub(crate) async fn list_search_opportunities(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
    Query(query): Query<SearchOpportunitiesQuery>,
) -> ApiResult<Json<SearchOpportunitiesView>> {
    let only = kind_asked(query.kind.as_deref())?;
    let limit = query.limit.unwrap_or(25);
    if !(1..=MOST_PER_KIND).contains(&limit) {
        return Err(refused("invalid_limit", "A kind holds 1 to 100 rows.").into());
    }
    let opened = open(&cx, &caller, project).await?;
    let txn = cx.txn(&opened.scope).await?;
    let asked = Asked {
        engine: query.engine.as_deref(),
        only,
        limit,
    };
    let found = opportunities_of(&cx, &txn, &opened, asked).await?;
    txn.rollback().await?;
    let send_to = super::send::targets(&cx, &opened.scope).await;
    Ok(Json(SearchOpportunitiesView {
        from: found.range.first.to_string(),
        to: found.range.last.to_string(),
        curve: found.curve.name().to_owned(),
        send_to,
        kinds: found.kinds,
    }))
}

/// What a caller asks of the opportunities.
#[derive(Debug, Clone, Copy)]
pub(super) struct Asked<'a> {
    pub(super) engine: Option<&'a str>,
    pub(super) only: Option<Kind>,
    pub(super) limit: u64,
}

/// The rows of each kind asked over a range, and the expected click rates they were measured against.
pub(super) struct Opportunities {
    pub(super) range: Days,
    pub(super) curve: Curve,
    /// In the fixed order of the kinds.
    pub(super) kinds: Vec<OpportunityKindView>,
}

/// The project's own expected click rates, from its web rows without the brand terms in the 90 settled days that end
/// the range; the starting table while it has too few.
async fn own_curve(
    txn: &TenantTxn,
    opened: &Opened,
    filter: &Filter,
    range: Days,
) -> Result<Curve, DbErr> {
    let terms = terms_in(txn, opened).await?;
    let without_brand = Filter {
        search_type: Some("web".to_owned()),
        brand: Some(Brand {
            terms,
            wanted: false,
        }),
        ..filter.clone()
    };
    let days = Days {
        first: range.last.minus(OWN_CURVE_DAYS - 1),
        last: range.last,
    };
    let positions = by_position(txn, &without_brand, days).await?;
    Ok(Curve::of(&positions))
}

/// The range of the last 28 settled days and the rows of each kind asked.
pub(super) async fn opportunities_of(
    cx: &ModuleContext,
    txn: &TenantTxn,
    opened: &Opened,
    asked: Asked<'_>,
) -> ApiResult<Opportunities> {
    let reading = search_connections(txn, opened, asked.engine).await?;
    let filter = Filter {
        project: opened.id(),
        connections: reading.iter().map(|connection| connection.id).collect(),
        ..Filter::default()
    };
    let range = range_or_settled(cx, txn, None, &filter.connections).await?;
    let curve = own_curve(txn, opened, &filter, range).await?;
    let wanted = |kind: Kind| asked.only.is_none_or(|only| only == kind);
    let limit = asked.limit;
    let mut kinds = Vec::new();
    let current = Ranges {
        after: range,
        before: None,
    };
    let least = Least::Impressions(FEWEST_IMPRESSIONS);
    let queries = reaching(txn, &filter, Group::Query, current, least).await?;
    if wanted(Kind::AlmostThere) {
        let rows = almost_rows(&queries, &curve);
        kinds.push(kind_view(Kind::AlmostThere, rows, limit));
    }
    if wanted(Kind::LowClickRate) {
        let pages = reaching(txn, &filter, Group::Page, current, least).await?;
        let rows = low_rate_rows(&queries, &pages, &curve);
        kinds.push(kind_view(Kind::LowClickRate, rows, limit));
    }
    if wanted(Kind::TwoPages) {
        let rows = two_pages_rows(txn, &filter, range, &queries).await?;
        kinds.push(kind_view(Kind::TwoPages, rows, limit));
    }
    if wanted(Kind::LosingClicks) {
        let ranges = Ranges {
            after: range,
            before: Some(compared(range, Compare::Previous)),
        };
        let least = Least::ClicksBefore(LOSING_CLICKS);
        let pages = reaching(txn, &filter, Group::Page, ranges, least).await?;
        kinds.push(kind_view(Kind::LosingClicks, losing_rows(&pages), limit));
    }
    if wanted(Kind::NewQuery) {
        let rows = new_rows(txn, &filter, range, &queries).await?;
        kinds.push(kind_view(Kind::NewQuery, rows, limit));
    }
    if wanted(Kind::Decaying) {
        let rows = decaying_rows(txn, &filter, range).await?;
        kinds.push(kind_view(Kind::Decaying, rows, limit));
    }
    Ok(Opportunities {
        range,
        curve,
        kinds,
    })
}

pub(crate) fn list_opportunities_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_search_opportunities"))
        .description("List what to do next from a project's own search rows of the last 28 settled days: queries almost on the first page, rows with a low click rate, queries two pages share, pages losing clicks, new queries and decaying pages, each with its numbers, the clicks it could gain and advice.")
        .hints(ToolHints::reads())
}
