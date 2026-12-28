// SPDX-License-Identifier: Apache-2.0
//! Search performance: clicks, impressions, click rate and average position of a project, over a range and compared
//! with another, as points of a chart and as rows of one group, filtered, sorted and paged, or as CSV.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use axum::http::header;
use axum::response::{IntoResponse, Response};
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

use super::brand::terms_of;
use super::{Opened, open};
use crate::domain::brand::is_brand;
use crate::domain::days::Days;
use crate::domain::figures::{
    Compare, Points, Sums, change, compared, last_settled_weeks, point_of, whole,
};
use crate::store::connections::connections_of;
use crate::store::search::{
    self, Brand, Filter, Group, GroupPage, Grouped, Measure, Ranges, Sort, Text,
};
use crate::store::search_days::{DayMarks, day_marks, newest_settled};
use crate::tables::setup::connection;

/// The fewest and the most rows of a page.
const FEWEST_ROWS: u64 = 25;
const MOST_ROWS: u64 = 1_000;
/// The rows of a page when none is asked.
const USUAL_ROWS: u64 = 100;
/// The most rows of an answer as CSV.
const MOST_CSV_ROWS: u64 = 50_000;

/// What a person asks of the search figures.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchPerformanceQuery {
    /// The first day, `YYYY-MM-DD`; with `to`. The last 28 settled days when both are left out.
    #[serde(default)]
    pub(crate) from: Option<String>,
    /// The last day.
    #[serde(default)]
    pub(crate) to: Option<String>,
    /// `day`, `week` (from Monday) or `month`.
    #[serde(default)]
    pub(crate) points: Option<String>,
    /// `previous` for the days just before, `year` for the same days 52 weeks earlier.
    #[serde(default)]
    pub(crate) compare: Option<String>,
    /// A text the query holds, does not hold or is, as `queryMatch` says.
    #[serde(default)]
    pub(crate) query: Option<String>,
    /// `contains`, `not_contains` or `is`.
    #[serde(default)]
    pub(crate) query_match: Option<String>,
    /// A text the page holds, starts with or is, as `pageMatch` says.
    #[serde(default)]
    pub(crate) page: Option<String>,
    /// `contains`, `starts_with` or `is`.
    #[serde(default)]
    pub(crate) page_match: Option<String>,
    /// A country as the source gives it.
    #[serde(default)]
    pub(crate) country: Option<String>,
    /// `desktop`, `mobile`, `tablet` or `unknown`.
    #[serde(default)]
    pub(crate) device: Option<String>,
    /// `web`, `image`, `video`, `news` or `discover`.
    #[serde(default)]
    pub(crate) search_type: Option<String>,
    /// The search engine of the source, such as `google` or `bing`.
    #[serde(default)]
    pub(crate) engine: Option<String>,
    /// `all`, `brand` or `not_brand`.
    #[serde(default)]
    pub(crate) brand: Option<String>,
    /// `date`, `query`, `page`, `country`, `device` or `search_type`.
    #[serde(default)]
    pub(crate) group: Option<String>,
    /// `clicks`, `impressions`, `ctr` or `position`, or one of them with `_change`.
    #[serde(default)]
    pub(crate) sort: Option<String>,
    /// `asc` or `desc`.
    #[serde(default)]
    pub(crate) order: Option<String>,
    /// 25 to 1,000 rows.
    #[serde(default)]
    pub(crate) limit: Option<u64>,
    #[serde(default)]
    pub(crate) offset: Option<u64>,
    /// `json` or `csv`.
    #[serde(default)]
    pub(crate) format: Option<String>,
}

/// The four measures of a range.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MeasuresView {
    pub(crate) clicks: i64,
    pub(crate) impressions: i64,
    /// Clicks over impressions; nothing without impressions.
    pub(crate) ctr: Option<f64>,
    /// Weighted by impressions, to one decimal.
    pub(crate) position: Option<f64>,
}

impl From<Sums> for MeasuresView {
    fn from(sums: Sums) -> Self {
        Self {
            clicks: sums.clicks,
            impressions: sums.impressions,
            ctr: sums.click_rate(),
            position: sums.position(),
        }
    }
}

/// How the measures changed from the range compared with.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChangeView {
    pub(crate) clicks: f64,
    /// The share of the change, where there were clicks before.
    pub(crate) clicks_share: Option<f64>,
    pub(crate) impressions: f64,
    pub(crate) impressions_share: Option<f64>,
    pub(crate) ctr: Option<f64>,
    /// Negative when the position got better.
    pub(crate) position: Option<f64>,
}

fn change_of(before: Sums, after: Sums) -> ChangeView {
    let clicks = change(whole(before.clicks), whole(after.clicks));
    let impressions = change(whole(before.impressions), whole(after.impressions));
    let both = |one: Option<f64>, two: Option<f64>| one.zip(two).map(|(one, two)| two - one);
    ChangeView {
        clicks: clicks.difference,
        clicks_share: clicks.share,
        impressions: impressions.difference,
        impressions_share: impressions.share,
        ctr: both(before.click_rate(), after.click_rate()),
        position: both(before.position(), after.position()),
    }
}

/// A group, or a point of the chart, with the range compared with.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchRowView {
    /// The value of the group, or the first day of the point.
    pub(crate) key: String,
    #[serde(flatten)]
    pub(crate) measures: MeasuresView,
    /// In the range compared with.
    pub(crate) before: Option<MeasuresView>,
    pub(crate) change: Option<ChangeView>,
    /// For a query: whether it names the brand.
    pub(crate) brand: Option<bool>,
}

/// A point of the chart, with what is known of its days.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchPointView {
    #[serde(flatten)]
    pub(crate) row: SearchRowView,
    /// Days of the point no source has read.
    pub(crate) not_read: u32,
    /// Days where a source stopped at its row limit, or may not have counted every visit.
    pub(crate) cut: u32,
    /// Days a source may still change.
    pub(crate) fresh: u32,
}

/// The days of the range and what is known of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchDaysView {
    pub(crate) days: u32,
    pub(crate) not_read: u32,
    pub(crate) cut: u32,
    pub(crate) fresh: u32,
}

/// What the source hid as rare queries: the totals less the rows.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HiddenQueriesView {
    pub(crate) clicks: i64,
    pub(crate) impressions: i64,
    /// The share of the clicks; nothing without clicks.
    pub(crate) clicks_share: Option<f64>,
}

/// The brand queries and the others.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BrandSplitView {
    pub(crate) terms: Vec<String>,
    pub(crate) brand: MeasuresView,
    pub(crate) not_brand: MeasuresView,
}

/// The search performance of a project.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchPerformanceView {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) compare_from: Option<String>,
    pub(crate) compare_to: Option<String>,
    /// The sources whose rows count.
    pub(crate) sources: Vec<String>,
    pub(crate) totals: SearchRowView,
    pub(crate) points: Vec<SearchPointView>,
    pub(crate) rows: Vec<SearchRowView>,
    /// The rows of the group in all, for paging.
    pub(crate) total_rows: u64,
    pub(crate) days: SearchDaysView,
    /// Only where the figures come from the totals.
    pub(crate) hidden_queries: Option<HiddenQueriesView>,
    /// Only when no brand filter is set.
    pub(crate) brand_split: Option<BrandSplitView>,
}

pub(super) fn refused(code: &'static str, sentence: &str) -> Problem {
    Problem::new(422, code, sentence.to_owned())
}

fn day(text: &str) -> Result<Day, Problem> {
    Day::parse(text).ok_or_else(|| refused("invalid_day", "Give the day as YYYY-MM-DD."))
}

pub(super) fn chosen<T: Copy>(
    asked: Option<&str>,
    choices: &[(&str, T)],
    usual: T,
    sentence: &str,
) -> Result<T, Problem> {
    let Some(asked) = asked else {
        return Ok(usual);
    };
    let found = choices.iter().find(|(name, _)| *name == asked);
    found
        .map(|(_, value)| *value)
        .ok_or_else(|| refused("invalid_choice", sentence))
}

fn text_filter(
    text: Option<&String>,
    how: Option<&str>,
    choices: &[&str],
    sentence: &str,
) -> Result<Option<Text>, Problem> {
    let Some(text) = text.filter(|text| !text.trim().is_empty()) else {
        return Ok(None);
    };
    let how = how.unwrap_or("contains");
    if !choices.contains(&how) {
        return Err(refused("invalid_choice", sentence));
    }
    let text = text.trim().to_owned();
    Ok(Some(match how {
        "not_contains" => Text::NotContains(text),
        "is" => Text::Is(text),
        "starts_with" => Text::StartsWith(text),
        _ => Text::Contains(text),
    }))
}

/// What was asked, checked.
struct Asked {
    range: Option<Days>,
    points: Points,
    compare: Option<Compare>,
    group: Group,
    sort: Sort,
    limit: u64,
    offset: u64,
    csv: bool,
    brand: Option<bool>,
    filter: Filter,
    engine: Option<String>,
    /// The brand terms of the project.
    terms: Vec<String>,
}

/// The range asked, checked; nothing when neither day is given.
pub(super) fn range_asked(from: Option<&str>, to: Option<&str>) -> Result<Option<Days>, Problem> {
    let (from, to) = match (from, to) {
        (None, None) => return Ok(None),
        (Some(from), Some(to)) => (from, to),
        _ => {
            return Err(refused(
                "invalid_days",
                "Give both days of the range, or neither.",
            ));
        }
    };
    let days = Days {
        first: day(from)?,
        last: day(to)?,
    };
    if days.first > days.last {
        return Err(refused(
            "invalid_days",
            "The first day must not come after the last.",
        ));
    }
    Ok(Some(days))
}

/// Which brand queries are asked: all, the brand ones or the others.
pub(super) fn brand_asked(brand: Option<&str>) -> Result<Option<bool>, Problem> {
    chosen(
        brand,
        &[
            ("all", None),
            ("brand", Some(true)),
            ("not_brand", Some(false)),
        ],
        None,
        "Choose all, brand or not_brand.",
    )
}

fn group_asked(group: Option<&str>) -> Result<Group, Problem> {
    chosen(
        group,
        &[
            ("date", Group::Day),
            ("query", Group::Query),
            ("page", Group::Page),
            ("country", Group::Country),
            ("device", Group::Device),
            ("search_type", Group::SearchType),
        ],
        Group::Query,
        "Group by date, query, page, country, device or search_type.",
    )
}

/// The sort asked. A position is best low, so it is sorted up unless asked otherwise; its change and every other
/// measure down.
fn sort_asked(query: &SearchPerformanceQuery, compare: Option<Compare>) -> Result<Sort, Problem> {
    let sort_name = query.sort.as_deref().unwrap_or("clicks");
    let (measure_name, change) = sort_name
        .strip_suffix("_change")
        .map_or((sort_name, false), |name| (name, true));
    let measure = chosen(
        Some(measure_name),
        &[
            ("clicks", Measure::Clicks),
            ("impressions", Measure::Impressions),
            ("ctr", Measure::ClickRate),
            ("position", Measure::Position),
        ],
        Measure::Clicks,
        "Sort by clicks, impressions, ctr or position, or their change.",
    )?;
    let upward = measure == Measure::Position && !change;
    let descending = chosen(
        query.order.as_deref(),
        &[("asc", false), ("desc", true)],
        !upward,
        "Order asc or desc.",
    )?;
    Ok(Sort {
        measure,
        change: change && compare.is_some(),
        descending,
    })
}

fn filter_asked(query: &SearchPerformanceQuery) -> Result<Filter, Problem> {
    Ok(Filter {
        search_type: query.search_type.clone(),
        country: query.country.as_ref().map(|country| country.to_uppercase()),
        device: query.device.clone(),
        query: text_filter(
            query.query.as_ref(),
            query.query_match.as_deref(),
            &["contains", "not_contains", "is"],
            "Match the query with contains, not_contains or is.",
        )?,
        page: text_filter(
            query.page.as_ref(),
            query.page_match.as_deref(),
            &["contains", "starts_with", "is"],
            "Match the page with contains, starts_with or is.",
        )?,
        ..Filter::default()
    })
}

fn asked(query: &SearchPerformanceQuery) -> Result<Asked, Problem> {
    let points = chosen(
        query.points.as_deref(),
        &[
            ("day", Points::Day),
            ("week", Points::Week),
            ("month", Points::Month),
        ],
        Points::Day,
        "Choose points by day, week or month.",
    )?;
    let compare = chosen(
        query.compare.as_deref(),
        &[
            ("previous", Some(Compare::Previous)),
            ("year", Some(Compare::Year)),
            ("none", None),
        ],
        None,
        "Compare with previous, year or none.",
    )?;
    let csv = chosen(
        query.format.as_deref(),
        &[("json", false), ("csv", true)],
        false,
        "Answer as json or csv.",
    )?;
    let limit = query.limit.unwrap_or(USUAL_ROWS);
    if !csv && !(FEWEST_ROWS..=MOST_ROWS).contains(&limit) {
        return Err(refused("invalid_limit", "A page holds 25 to 1,000 rows."));
    }
    Ok(Asked {
        range: range_asked(query.from.as_deref(), query.to.as_deref())?,
        points,
        compare,
        group: group_asked(query.group.as_deref())?,
        sort: sort_asked(query, compare)?,
        limit: if csv { MOST_CSV_ROWS } else { limit },
        offset: if csv { 0 } else { query.offset.unwrap_or(0) },
        csv,
        brand: brand_asked(query.brand.as_deref())?,
        filter: filter_asked(query)?,
        engine: query.engine.clone(),
        terms: Vec::new(),
    })
}

fn row_view(grouped: &Grouped, compared: bool, terms: Option<&[String]>) -> SearchRowView {
    SearchRowView {
        key: grouped.key.clone(),
        measures: MeasuresView::from(grouped.after),
        before: compared.then(|| MeasuresView::from(grouped.before)),
        change: compared.then(|| change_of(grouped.before, grouped.after)),
        brand: terms.map(|terms| is_brand(&grouped.key, terms)),
    }
}

/// A point of the chart while its days are summed.
#[derive(Default)]
struct Bucket {
    after: Sums,
    before: Sums,
    not_read: u32,
    cut: u32,
    fresh: u32,
}

/// The points of the chart: the days of the range summed into days, weeks or months, each with the days compared with
/// at the same place.
fn points_of(
    range: Days,
    points: Points,
    after: &[Grouped],
    before: &[Grouped],
    marks: &DayMarks,
    compare: Option<Days>,
) -> Vec<SearchPointView> {
    let by_day = |rows: &[Grouped]| -> BTreeMap<String, Sums> {
        rows.iter()
            .map(|row| (row.key.clone(), row.after))
            .collect()
    };
    let (after, before) = (by_day(after), by_day(before));
    let mut buckets: BTreeMap<Day, Bucket> = BTreeMap::new();
    let mut day = range.first;
    let mut place = 0;
    while day <= range.last {
        let bucket = buckets.entry(point_of(day, points)).or_default();
        let mine = after.get(&day.to_string()).copied().unwrap_or_default();
        bucket.after = bucket.after.plus(mine);
        if let Some(days) = compare {
            let same_place = days.first.plus(place).to_string();
            let theirs = before.get(&same_place).copied().unwrap_or_default();
            bucket.before = bucket.before.plus(theirs);
        }
        bucket.not_read += u32::from(marks.not_read(day));
        bucket.cut += u32::from(marks.cut(day));
        bucket.fresh += u32::from(marks.fresh(day));
        day = day.next();
        place += 1;
    }
    let compared = compare.is_some();
    let point = |(start, bucket): (Day, Bucket)| {
        let grouped = Grouped {
            key: start.to_string(),
            after: bucket.after,
            before: bucket.before,
        };
        SearchPointView {
            row: row_view(&grouped, compared, None),
            not_read: bucket.not_read,
            cut: bucket.cut,
            fresh: bucket.fresh,
        }
    };
    buckets.into_iter().map(point).collect()
}

fn csv_of(rows: &[SearchRowView], compared: bool) -> String {
    let quoted = |text: &str| format!("\"{}\"", text.replace('"', "\"\""));
    let number = |value: Option<f64>| value.map_or_default(|value| value.to_string());
    let mut lines = vec![if compared {
        "key,clicks,impressions,ctr,position,clicks_before,impressions_before,ctr_before,position_before".to_owned()
    } else {
        "key,clicks,impressions,ctr,position".to_owned()
    }];
    for row in rows {
        let measures = &row.measures;
        let before = row.before.as_ref().filter(|_| compared);
        let before = before.map_or_default(|before| {
            format!(
                ",{},{},{},{}",
                before.clicks,
                before.impressions,
                number(before.ctr),
                number(before.position)
            )
        });
        lines.push(format!(
            "{},{},{},{},{}{before}",
            quoted(&row.key),
            measures.clicks,
            measures.impressions,
            number(measures.ctr),
            number(measures.position)
        ));
    }
    lines.join("\n") + "\n"
}

/// Read the search performance of a project
///
/// Without a filter on the query, the page or the brand, the figures come from the totals the sources give, which hold
/// the queries they hide; with one they come from the rows. The answer names the days not read, cut or still fresh.
#[utoipa::path(
    get,
    path = "/v1/projects/{projectId}/site-data/search",
    operation_id = "listSearchPerformance",
    params(("projectId" = Uuid, Path, description = "The project."), SearchPerformanceQuery),
    responses(
        (status = 200, description = "The measures, the points and one page of rows.", content(
            (SearchPerformanceView = "application/json"),
            (String = "text/csv")
        ))
    )
)]
pub(crate) async fn list_search_performance(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
    Query(query): Query<SearchPerformanceQuery>,
) -> ApiResult<Response> {
    let asked = asked(&query)?;
    let opened = open(&cx, &caller, project).await?;
    let csv = asked.csv;
    let view = performance_of(&cx, &opened, asked).await?;
    if csv {
        let compared = view.compare_from.is_some();
        let body = csv_of(&view.rows, compared);
        let headers = [(header::CONTENT_TYPE, "text/csv; charset=utf-8")];
        return Ok((headers, body).into_response());
    }
    Ok(Json(view).into_response())
}

/// The search performance of a project for what was asked, with the brand terms of the project.
async fn performance_of(
    cx: &ModuleContext,
    opened: &Opened,
    mut asked: Asked,
) -> ApiResult<SearchPerformanceView> {
    asked.terms = terms_of(cx, opened).await?.terms;
    asked.filter.brand = asked.brand.map(|wanted| Brand {
        terms: asked.terms.clone(),
        wanted,
    });
    performance(cx, opened, &mut asked).await
}

/// The search performance for the query of another module, read as the API reads it.
pub(crate) async fn read_performance(
    cx: &ModuleContext,
    opened: &Opened,
    query: &SearchPerformanceQuery,
) -> ApiResult<SearchPerformanceView> {
    performance_of(cx, opened, asked(query)?).await
}

/// The connections of a project that give search rows, of one engine if one is asked.
pub(super) async fn search_connections(
    txn: &TenantTxn,
    opened: &Opened,
    engine: Option<&str>,
) -> Result<Vec<connection::Model>, DbErr> {
    let connections = connections_of(txn, opened.id()).await?;
    let wanted = |row: &connection::Model| {
        let of_engine = engine.is_none_or(|engine| row.engine.as_deref() == Some(engine));
        row.gives_search && of_engine
    };
    Ok(connections.into_iter().filter(wanted).collect())
}

/// The range asked, or the last 28 days up to the newest settled one.
pub(super) async fn range_or_settled(
    cx: &ModuleContext,
    txn: &TenantTxn,
    asked: Option<Days>,
    connections: &[Uuid],
) -> Result<Days, DbErr> {
    if let Some(range) = asked {
        return Ok(range);
    }
    let yesterday = Day(cx.now().date()).previous();
    let newest = newest_settled(txn, connections).await?;
    Ok(last_settled_weeks(newest.unwrap_or(yesterday)))
}

/// The sums of each day of a range, from the rows when `rows` is true.
async fn days_of(
    txn: &TenantTxn,
    filter: &Filter,
    days: Days,
    rows: bool,
) -> Result<Vec<Grouped>, DbErr> {
    let only = Ranges {
        after: days,
        before: None,
    };
    let by_clicks = Sort {
        measure: Measure::Clicks,
        change: false,
        descending: true,
    };
    let every = (u64::from(days.count()), 0);
    let found = search::groups(txn, filter, Group::Day, only, by_clicks, every, rows).await?;
    Ok(found.groups)
}

/// What the totals hold beyond the rows, day by day and never below zero.
fn hidden_of(totals: &Grouped, total_days: &[Grouped], row_days: &[Grouped]) -> HiddenQueriesView {
    let shown: BTreeMap<&str, Sums> = row_days
        .iter()
        .map(|row| (row.key.as_str(), row.after))
        .collect();
    let per_day = total_days.iter().map(|total| {
        let rows = shown.get(total.key.as_str()).copied().unwrap_or_default();
        total.after.beyond(rows)
    });
    let hidden = per_day.fold(Sums::default(), Sums::plus);
    let all_clicks = totals.after.clicks;
    let share = (all_clicks > 0).then(|| whole(hidden.clicks) / whole(all_clicks));
    HiddenQueriesView {
        clicks: hidden.clicks,
        impressions: hidden.impressions,
        clicks_share: share,
    }
}

/// The brand queries and the others, from the rows.
async fn brand_split_of(
    txn: &TenantTxn,
    filter: &Filter,
    ranges: Ranges,
    terms: &[String],
) -> Result<BrandSplitView, DbErr> {
    let side = |wanted| Filter {
        brand: Some(Brand {
            terms: terms.to_vec(),
            wanted,
        }),
        ..filter.clone()
    };
    let brand = search::totals(txn, &side(true), ranges, true).await?;
    let not_brand = search::totals(txn, &side(false), ranges, true).await?;
    Ok(BrandSplitView {
        terms: terms.to_vec(),
        brand: MeasuresView::from(brand.after),
        not_brand: MeasuresView::from(not_brand.after),
    })
}

async fn performance(
    cx: &ModuleContext,
    opened: &Opened,
    asked: &mut Asked,
) -> ApiResult<SearchPerformanceView> {
    let txn = cx.txn(&opened.scope).await?;
    let reading = search_connections(&txn, opened, asked.engine.as_deref()).await?;
    asked.filter.project = opened.id();
    asked.filter.connections = reading.iter().map(|row| row.id).collect();
    let ids = asked.filter.connections.clone();
    let range = range_or_settled(cx, &txn, asked.range, &ids).await?;
    let before = asked.compare.map(|compare| compared(range, compare));
    let ranges = Ranges {
        after: range,
        before,
    };
    let from_rows = asked.filter.needs_rows();
    let totals = search::totals(&txn, &asked.filter, ranges, from_rows).await?;
    let compared = before.is_some();
    let page = (asked.limit, asked.offset);
    let GroupPage { groups, total } = search::groups(
        &txn,
        &asked.filter,
        asked.group,
        ranges,
        asked.sort,
        page,
        false,
    )
    .await?;
    let marks = day_marks(&txn, &ids, range).await?;
    let after_days = days_of(&txn, &asked.filter, range, false).await?;
    let before_days = match before {
        Some(days) => days_of(&txn, &asked.filter, days, false).await?,
        None => Vec::new(),
    };
    let hidden = if from_rows {
        None
    } else {
        let shown = days_of(&txn, &asked.filter, range, true).await?;
        Some(hidden_of(&totals, &after_days, &shown))
    };
    let brand_split = if asked.filter.brand.is_none() {
        Some(brand_split_of(&txn, &asked.filter, ranges, &asked.terms).await?)
    } else {
        None
    };
    txn.rollback().await?;
    let points = points_of(
        range,
        asked.points,
        &after_days,
        &before_days,
        &marks,
        before,
    );
    let queries = (asked.group == Group::Query).then_some(asked.terms.as_slice());
    Ok(SearchPerformanceView {
        from: range.first.to_string(),
        to: range.last.to_string(),
        compare_from: before.map(|days| days.first.to_string()),
        compare_to: before.map(|days| days.last.to_string()),
        sources: reading.iter().map(|row| row.plugin_id.clone()).collect(),
        totals: row_view(&totals, compared, None),
        points,
        rows: groups
            .iter()
            .map(|grouped| row_view(grouped, compared, queries))
            .collect(),
        total_rows: total,
        days: marks.summary(range),
        hidden_queries: hidden,
        brand_split,
    })
}

pub(crate) fn list_performance_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_search_performance"))
        .description("Read a project's own search performance from its connected sources: clicks, impressions, click rate and average position over a range, compared with the days before or a year earlier, as points by day, week or month and as rows by query, page, country, device or search type, with filters, the brand split and the share of hidden queries.")
        .hints(ToolHints::reads())
}

impl DayMarks {
    /// What is known of the days of a range.
    pub(crate) fn summary(&self, range: Days) -> SearchDaysView {
        let mut days = SearchDaysView {
            days: range.count(),
            not_read: 0,
            cut: 0,
            fresh: 0,
        };
        let mut day = range.first;
        while day <= range.last {
            days.not_read += u32::from(self.not_read(day));
            days.cut += u32::from(self.cut(day));
            days.fresh += u32::from(self.fresh(day));
            day = day.next();
        }
        days
    }
}
