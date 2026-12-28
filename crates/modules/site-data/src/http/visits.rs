// SPDX-License-Identifier: Apache-2.0
//! Visits: sessions, users, key events and revenue of a project's landing pages, by Pinler's own channels, over a range
//! and compared with another, as points of a chart and as rows of one group; and the visits that came from answer
//! engines, told by the host of their source when they are read.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::contract::Nothing;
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

use super::search::{SearchDaysView, chosen, range_asked, refused};
use super::{Opened, open};
use crate::domain::channels::channel_as_read;
use crate::domain::days::Days;
use crate::domain::engines::AnswerEngines;
use crate::domain::figures::{Compare, Points, compared, last_settled_weeks, point_of};
use crate::domain::visits::{Given, VisitSums, change_of};
use crate::reach;
use crate::store::connections::connections_of;
use crate::store::search::{Ranges, Text};
use crate::store::search_days::{day_marks_of, newest_settled_of};
use crate::store::visits::{VisitFilter, VisitKey, VisitPart, parts};
use crate::tables::kinds::{Channel, Data};
use crate::tables::setup::connection;

/// The fewest and the most rows of a page, and the rows of a page when none is asked.
const FEWEST_ROWS: u64 = 25;
const MOST_ROWS: u64 = 1_000;
const USUAL_ROWS: u64 = 100;

/// What a person reads when no connected source names the site a visit came from.
const CANNOT_TELL: &str = "The connected visits sources do not say which site a visit came from, so visits from answer engines cannot be told apart.";

/// The channels as the answer names them.
const CHANNELS: [(&str, Channel); 8] = [
    ("organic_search", Channel::OrganicSearch),
    ("answer_engine", Channel::AnswerEngine),
    ("paid_search", Channel::PaidSearch),
    ("referral", Channel::Referral),
    ("social", Channel::Social),
    ("email", Channel::Email),
    ("direct", Channel::Direct),
    ("other", Channel::Other),
];

fn channel_name(channel: Channel) -> &'static str {
    let found = CHANNELS.iter().find(|(_, one)| *one == channel);
    found.map_or("other", |(name, _)| name)
}

/// What a person asks of the visits.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
#[serde(rename_all = "camelCase")]
pub(crate) struct VisitsQuery {
    /// The first day, `YYYY-MM-DD`; with `to`. The last 28 settled days when both are left out.
    #[serde(default)]
    pub(crate) from: Option<String>,
    /// The last day.
    #[serde(default)]
    pub(crate) to: Option<String>,
    /// `day`, `week` (from Monday) or `month`.
    #[serde(default)]
    pub(crate) points: Option<String>,
    /// `previous` for the days just before, `year` for the same days 52 weeks earlier, or `none`.
    #[serde(default)]
    pub(crate) compare: Option<String>,
    /// A text the landing page holds, starts with or is, as `pageMatch` says.
    #[serde(default)]
    pub(crate) page: Option<String>,
    /// `contains`, `starts_with` or `is`.
    #[serde(default)]
    pub(crate) page_match: Option<String>,
    /// `organic_search`, `answer_engine`, `paid_search`, `referral`, `social`, `email`, `direct` or `other`.
    #[serde(default)]
    pub(crate) channel: Option<String>,
    /// A text the source holds.
    #[serde(default)]
    pub(crate) source: Option<String>,
    /// `date`, `page`, `channel` or `source`.
    #[serde(default)]
    pub(crate) group: Option<String>,
    /// `sessions`, `users` or `key_events`, or one of them with `_change`.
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
}

/// An amount in one currency.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MoneyView {
    /// Millionths of the currency.
    pub(crate) micros: i64,
    pub(crate) currency: String,
}

/// The visit measures of a range. A measure no connected source gives is `null`, never 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VisitMeasuresView {
    pub(crate) sessions: Option<i64>,
    pub(crate) users: Option<i64>,
    pub(crate) key_events: Option<i64>,
    /// Each currency apart.
    pub(crate) revenue: Option<Vec<MoneyView>>,
}

fn measures_view(given: Given, sums: &VisitSums) -> VisitMeasuresView {
    let shown = given.shown(sums);
    let money = shown
        .revenue
        .into_iter()
        .map(|(currency, micros)| MoneyView { micros, currency });
    VisitMeasuresView {
        sessions: shown.sessions,
        users: shown.users,
        key_events: shown.key_events,
        revenue: given.revenue.then(|| money.collect()),
    }
}

/// How the counts changed from the range compared with.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VisitChangeView {
    pub(crate) sessions: Option<f64>,
    /// The share of the change, where there were sessions before.
    pub(crate) sessions_share: Option<f64>,
    pub(crate) users: Option<f64>,
    pub(crate) users_share: Option<f64>,
    pub(crate) key_events: Option<f64>,
    pub(crate) key_events_share: Option<f64>,
}

fn change_view(given: Given, before: &VisitSums, after: &VisitSums) -> VisitChangeView {
    let (before, after) = (given.shown(before), given.shown(after));
    let sessions = change_of(before.sessions, after.sessions);
    let users = change_of(before.users, after.users);
    let key_events = change_of(before.key_events, after.key_events);
    VisitChangeView {
        sessions: sessions.map(|change| change.difference),
        sessions_share: sessions.and_then(|change| change.share),
        users: users.map(|change| change.difference),
        users_share: users.and_then(|change| change.share),
        key_events: key_events.map(|change| change.difference),
        key_events_share: key_events.and_then(|change| change.share),
    }
}

/// A group, or a point of the chart, with the range compared with.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VisitRowView {
    /// The value of the group, or the first day of the point.
    pub(crate) key: String,
    #[serde(flatten)]
    pub(crate) measures: VisitMeasuresView,
    /// In the range compared with.
    pub(crate) before: Option<VisitMeasuresView>,
    pub(crate) change: Option<VisitChangeView>,
}

/// The sums of a group in both ranges.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Both {
    after: VisitSums,
    before: VisitSums,
}

impl Both {
    fn add(&mut self, part: &VisitPart) {
        self.after = std::mem::take(&mut self.after).plus(&part.after);
        self.before = std::mem::take(&mut self.before).plus(&part.before);
    }

    fn row(&self, key: String, given: Given, compared: bool) -> VisitRowView {
        VisitRowView {
            key,
            measures: measures_view(given, &self.after),
            before: compared.then(|| measures_view(given, &self.before)),
            change: compared.then(|| change_view(given, &self.before, &self.after)),
        }
    }
}

/// A point of the chart, with what is known of its days.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VisitPointView {
    #[serde(flatten)]
    pub(crate) row: VisitRowView,
    /// Days of the point no source has read.
    pub(crate) not_read: u32,
    /// Days a source may still change.
    pub(crate) fresh: u32,
}

/// The visits of a project.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VisitsView {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) compare_from: Option<String>,
    pub(crate) compare_to: Option<String>,
    /// The sources whose visits count.
    pub(crate) sources: Vec<String>,
    /// The measures some source gives: `sessions`, `users`, `keyEvents`, `revenue`.
    pub(crate) given: Vec<String>,
    pub(crate) totals: VisitRowView,
    pub(crate) points: Vec<VisitPointView>,
    pub(crate) rows: Vec<VisitRowView>,
    /// The rows of the group in all, for paging.
    pub(crate) total_rows: u64,
    pub(crate) days: SearchDaysView,
}

/// What a group is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisitGroup {
    Date,
    Page,
    Channel,
    Source,
}

/// The count a row is sorted by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Count {
    Sessions,
    Users,
    KeyEvents,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct VisitSort {
    count: Count,
    change: bool,
    descending: bool,
}

/// What was asked, checked.
struct Asked {
    range: Option<Days>,
    points: Points,
    compare: Option<Compare>,
    channel: Option<Channel>,
    group: VisitGroup,
    sort: VisitSort,
    limit: u64,
    offset: u64,
    filter: VisitFilter,
}

fn compare_asked(
    compare: Option<&str>,
    usual: Option<Compare>,
) -> Result<Option<Compare>, Problem> {
    let choices = [
        ("previous", Some(Compare::Previous)),
        ("year", Some(Compare::Year)),
        ("none", None),
    ];
    chosen(
        compare,
        &choices,
        usual,
        "Compare with previous, year or none.",
    )
}

fn page_asked(page: Option<&String>, how: Option<&str>) -> Result<Option<Text>, Problem> {
    let Some(page) = page.map(|page| page.trim()).filter(|page| !page.is_empty()) else {
        return Ok(None);
    };
    let page = page.to_owned();
    let how = how.unwrap_or("contains");
    if !["contains", "starts_with", "is"].contains(&how) {
        return Err(refused(
            "invalid_choice",
            "Match the page with contains, starts_with or is.",
        ));
    }
    Ok(Some(match how {
        "starts_with" => Text::StartsWith(page),
        "is" => Text::Is(page),
        _ => Text::Contains(page),
    }))
}

fn sort_asked(query: &VisitsQuery, compare: Option<Compare>) -> Result<VisitSort, Problem> {
    let sort_name = query.sort.as_deref().unwrap_or("sessions");
    let (count_name, change) = sort_name
        .strip_suffix("_change")
        .map_or((sort_name, false), |name| (name, true));
    let counts = [
        ("sessions", Count::Sessions),
        ("users", Count::Users),
        ("key_events", Count::KeyEvents),
    ];
    let sentence = "Sort by sessions, users or key_events, or their change.";
    let count = chosen(Some(count_name), &counts, Count::Sessions, sentence)?;
    let orders = [("asc", false), ("desc", true)];
    let descending = chosen(query.order.as_deref(), &orders, true, "Order asc or desc.")?;
    Ok(VisitSort {
        count,
        change: change && compare.is_some(),
        descending,
    })
}

fn asked(query: &VisitsQuery) -> Result<Asked, Problem> {
    let points = [
        ("day", Points::Day),
        ("week", Points::Week),
        ("month", Points::Month),
    ];
    let points = chosen(
        query.points.as_deref(),
        &points,
        Points::Day,
        "Choose points by day, week or month.",
    )?;
    let compare = compare_asked(query.compare.as_deref(), None)?;
    let channels = CHANNELS.map(|(name, channel)| (name, Some(channel)));
    let sentence = "Choose organic_search, answer_engine, paid_search, referral, social, email, direct or other.";
    let channel = chosen(query.channel.as_deref(), &channels, None, sentence)?;
    let groups = [
        ("date", VisitGroup::Date),
        ("page", VisitGroup::Page),
        ("channel", VisitGroup::Channel),
        ("source", VisitGroup::Source),
    ];
    let sentence = "Group by date, page, channel or source.";
    let group = chosen(query.group.as_deref(), &groups, VisitGroup::Page, sentence)?;
    let limit = query.limit.unwrap_or(USUAL_ROWS);
    if !(FEWEST_ROWS..=MOST_ROWS).contains(&limit) {
        return Err(refused("invalid_limit", "A page holds 25 to 1,000 rows."));
    }
    let source = query
        .source
        .as_ref()
        .map(|source| source.trim())
        .filter(|source| !source.is_empty());
    Ok(Asked {
        range: range_asked(query.from.as_deref(), query.to.as_deref())?,
        points,
        compare,
        channel,
        group,
        sort: sort_asked(query, compare)?,
        limit,
        offset: query.offset.unwrap_or(0),
        filter: VisitFilter {
            page: page_asked(query.page.as_ref(), query.page_match.as_deref())?,
            source: source.map(|source| Text::Contains(source.to_owned())),
            ..VisitFilter::default()
        },
    })
}

/// The connections of a project that give visits.
async fn visit_connections(
    txn: &TenantTxn,
    opened: &Opened,
) -> Result<Vec<connection::Model>, DbErr> {
    let connections = connections_of(txn, opened.id()).await?;
    Ok(connections
        .into_iter()
        .filter(|row| row.gives_visits)
        .collect())
}

/// The range asked, or the last 28 days up to the newest settled day of visits.
async fn visit_range(
    cx: &ModuleContext,
    txn: &TenantTxn,
    asked: Option<Days>,
    connections: &[Uuid],
) -> Result<Days, DbErr> {
    if let Some(range) = asked {
        return Ok(range);
    }
    let yesterday = Day(cx.now().date()).previous();
    let newest = newest_settled_of(txn, connections, Data::Visits).await?;
    Ok(last_settled_weeks(newest.unwrap_or(yesterday)))
}

/// The parts whose channel, as read with the answer engine list, is the one asked.
fn of_channel(
    found: Vec<VisitPart>,
    engines: &AnswerEngines,
    channel: Option<Channel>,
) -> Vec<VisitPart> {
    let read = found.into_iter().map(|mut part| {
        part.channel = channel_as_read(engines, part.channel, part.source.as_deref());
        part
    });
    read.filter(|part| channel.is_none_or(|channel| part.channel == channel))
        .collect()
}

fn count_of(sums: &VisitSums, count: Count) -> i64 {
    let value = match count {
        Count::Sessions => sums.sessions,
        Count::Users => sums.users,
        Count::KeyEvents => sums.key_events,
    };
    value.unwrap_or_default()
}

/// The groups sorted as asked, then by key.
fn sorted(groups: BTreeMap<String, Both>, sort: VisitSort) -> Vec<(String, Both)> {
    let value = |both: &Both| {
        let after = count_of(&both.after, sort.count);
        if sort.change {
            after.saturating_sub(count_of(&both.before, sort.count))
        } else {
            after
        }
    };
    let mut rows: Vec<(String, Both)> = groups.into_iter().collect();
    rows.sort_by(|one, other| {
        let order = value(&one.1).cmp(&value(&other.1));
        let order = if sort.descending {
            order.reverse()
        } else {
            order
        };
        order.then_with(|| one.0.cmp(&other.0))
    });
    rows
}

/// The points of the chart: the days of the range summed into days, weeks or months, each with the days compared with
/// at the same place.
fn points_of(
    days: &[VisitPart],
    range: Days,
    points: Points,
    compare: Option<Days>,
) -> BTreeMap<Day, Both> {
    let mut after: BTreeMap<String, VisitSums> = BTreeMap::new();
    let mut before: BTreeMap<String, VisitSums> = BTreeMap::new();
    for part in days {
        let kept = after.entry(part.key.clone()).or_default();
        *kept = std::mem::take(kept).plus(&part.after);
        let kept = before.entry(part.key.clone()).or_default();
        *kept = std::mem::take(kept).plus(&part.before);
    }
    let mut buckets: BTreeMap<Day, Both> = BTreeMap::new();
    let (mut day, mut place) = (range.first, 0);
    while day <= range.last {
        let bucket = buckets.entry(point_of(day, points)).or_default();
        if let Some(mine) = after.get(&day.to_string()) {
            bucket.after = std::mem::take(&mut bucket.after).plus(mine);
        }
        let theirs = compare.and_then(|days| before.get(&days.first.plus(place).to_string()));
        if let Some(theirs) = theirs {
            bucket.before = std::mem::take(&mut bucket.before).plus(theirs);
        }
        day = day.next();
        place += 1;
    }
    buckets
}

/// The groups of the rows asked.
async fn groups_of(
    txn: &TenantTxn,
    asked: &Asked,
    ranges: Ranges,
    engines: &AnswerEngines,
    by_day: &[VisitPart],
) -> Result<BTreeMap<String, Both>, DbErr> {
    let found = match asked.group {
        VisitGroup::Date => by_day.to_vec(),
        VisitGroup::Page => {
            let found = parts(txn, &asked.filter, VisitKey::Page, ranges).await?;
            of_channel(found, engines, asked.channel)
        }
        VisitGroup::Channel | VisitGroup::Source => {
            let found = parts(txn, &asked.filter, VisitKey::Channel, ranges).await?;
            of_channel(found, engines, asked.channel)
        }
    };
    let mut groups: BTreeMap<String, Both> = BTreeMap::new();
    for part in &found {
        let key = match asked.group {
            VisitGroup::Date | VisitGroup::Page => part.key.clone(),
            VisitGroup::Channel => channel_name(part.channel).to_owned(),
            VisitGroup::Source => part.source.clone().unwrap_or_default(),
        };
        groups.entry(key).or_default().add(part);
    }
    Ok(groups)
}

/// Read the visits of a project
///
/// Sessions, users, key events and revenue of the project's landing pages from its connected visits sources, by
/// Pinler's own channels with the source's words kept beside them. A measure no connected source gives is `null`,
/// never 0, and revenue keeps each currency. A source on the answer engine list makes the channel answer engine,
/// whatever the source said.
#[utoipa::path(
    get,
    path = "/v1/projects/{projectId}/site-data/visits",
    operation_id = "listVisits",
    params(("projectId" = Uuid, Path, description = "The project."), VisitsQuery),
    responses((status = 200, description = "The measures, the points and one page of rows.", body = VisitsView))
)]
pub(crate) async fn list_visits(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
    Query(query): Query<VisitsQuery>,
) -> ApiResult<Json<VisitsView>> {
    let asked = asked(&query)?;
    let opened = open(&cx, &caller, project).await?;
    Ok(Json(visits_of(&cx, &opened, asked).await?))
}

/// The visits for the query of another module, read as the API reads them.
pub(crate) async fn read_visits(
    cx: &ModuleContext,
    opened: &Opened,
    query: &VisitsQuery,
) -> ApiResult<VisitsView> {
    visits_of(cx, opened, asked(query)?).await
}

/// The visits of a project for what was asked.
async fn visits_of(cx: &ModuleContext, opened: &Opened, mut asked: Asked) -> ApiResult<VisitsView> {
    let engines = AnswerEngines::built_in();
    let txn = cx.txn(&opened.scope).await?;
    let reading = visit_connections(&txn, opened).await?;
    asked.filter.project = opened.id();
    asked.filter.connections = reading.iter().map(|row| row.id).collect();
    let ids = asked.filter.connections.clone();
    let range = visit_range(cx, &txn, asked.range, &ids).await?;
    let before = asked.compare.map(|compare| compared(range, compare));
    let ranges = Ranges {
        after: range,
        before,
    };
    let by_day = parts(&txn, &asked.filter, VisitKey::Day, ranges).await?;
    let by_day = of_channel(by_day, &engines, asked.channel);
    let groups = groups_of(&txn, &asked, ranges, &engines, &by_day).await?;
    let marks = day_marks_of(&txn, &ids, range, Data::Visits).await?;
    txn.rollback().await?;
    let sums = by_day.iter().flat_map(|part| [&part.after, &part.before]);
    let given = Given::of(sums);
    let mut totals = Both::default();
    for part in &by_day {
        totals.add(part);
    }
    let compared = before.is_some();
    let points = points_of(&by_day, range, asked.points, before)
        .into_iter()
        .map(|(start, both)| {
            let (mut not_read, mut fresh, mut day) = (0, 0, start);
            while day <= range.last && point_of(day, asked.points) == start {
                not_read += u32::from(marks.not_read(day));
                fresh += u32::from(marks.fresh(day));
                day = day.next();
            }
            VisitPointView {
                row: both.row(start.to_string(), given, compared),
                not_read,
                fresh,
            }
        });
    let total_rows = u64::try_from(groups.len()).unwrap_or(u64::MAX);
    let page = sorted(groups, asked.sort).into_iter();
    let skip = usize::try_from(asked.offset).unwrap_or(usize::MAX);
    let take = usize::try_from(asked.limit).unwrap_or(usize::MAX);
    let rows = page
        .skip(skip)
        .take(take)
        .map(|(key, both)| both.row(key, given, compared));
    Ok(VisitsView {
        from: range.first.to_string(),
        to: range.last.to_string(),
        compare_from: before.map(|days| days.first.to_string()),
        compare_to: before.map(|days| days.last.to_string()),
        sources: reading.iter().map(|row| row.plugin_id.clone()).collect(),
        given: given.names(),
        totals: totals.row("total".to_owned(), given, compared),
        points: points.collect(),
        rows: rows.collect(),
        total_rows,
        days: marks.summary(range),
    })
}

pub(crate) fn list_visits_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_visits"))
        .description("Read a project's own visits from its connected analytics sources: sessions, users, key events and revenue over a range, compared with the days before or a year earlier, as points by day, week or month and as rows by date, landing page, channel or source, with filters on page, channel and source. A measure the sources do not give is null, never 0.")
        .hints(ToolHints::reads())
}

/// What a person asks of the visits from answer engines.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
#[serde(rename_all = "camelCase")]
pub(crate) struct AnswerEngineVisitsQuery {
    /// The first day, `YYYY-MM-DD`; with `to`. The last 28 settled days when both are left out.
    #[serde(default)]
    pub(crate) from: Option<String>,
    /// The last day.
    #[serde(default)]
    pub(crate) to: Option<String>,
    /// `previous` (when not given), `year` or `none`.
    #[serde(default)]
    pub(crate) compare: Option<String>,
    /// 25 to 1,000 rows of landing pages.
    #[serde(default)]
    pub(crate) limit: Option<u64>,
    #[serde(default)]
    pub(crate) offset: Option<u64>,
}

/// The visits from one answer engine to one landing page.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EnginePageView {
    pub(crate) engine: String,
    #[serde(flatten)]
    pub(crate) row: VisitRowView,
}

/// The visits from one answer engine on one day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EngineDayView {
    pub(crate) day: String,
    pub(crate) engine: String,
    #[serde(flatten)]
    pub(crate) measures: VisitMeasuresView,
}

/// The visits from answer engines.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AnswerEngineVisitsView {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) compare_from: Option<String>,
    pub(crate) compare_to: Option<String>,
    pub(crate) sources: Vec<String>,
    /// False when no connected source names the site a visit came from.
    pub(crate) can_tell: bool,
    /// What a person reads when these visits cannot be told apart.
    pub(crate) message: Option<String>,
    pub(crate) given: Vec<String>,
    /// Every visit from an answer engine.
    pub(crate) totals: VisitRowView,
    /// Each engine, the most sessions first; the key is the id of the engine.
    pub(crate) engines: Vec<VisitRowView>,
    /// Each engine and landing page, the most sessions first.
    pub(crate) pages: Vec<EnginePageView>,
    pub(crate) total_pages: u64,
    /// Each engine and day of the range.
    pub(crate) days: Vec<EngineDayView>,
}

/// Whether a connected visits source names the site a visit came from. A source that cannot be reached now does not
/// hide the visits read before, and without any source there is nothing to tell.
async fn can_tell(cx: &ModuleContext, opened: &Opened, reading: &[connection::Model]) -> bool {
    if reading.is_empty() {
        return true;
    }
    for connection in reading {
        let plugin = &connection.plugin_id;
        let Ok(source) = reach::source(cx, &opened.scope, plugin, connection.account_id).await
        else {
            return true;
        };
        match source.describe(&opened.call, Nothing {}).await {
            Ok(description) if !description.source_hosts => {}
            _ => return true,
        }
    }
    false
}

/// The parts from answer engines, each with the id of its engine.
fn from_engines<'a>(
    found: &'a [VisitPart],
    engines: &'a AnswerEngines,
) -> impl Iterator<Item = (&'a str, &'a VisitPart)> {
    found
        .iter()
        .filter_map(|part| Some((engines.engine_of(part.source.as_deref())?, part)))
}

/// Read the visits from answer engines
///
/// The visits whose source is an answer engine, per engine, landing page and day, with the change against the days
/// before. The engines are told by the host of the source, from a list of the module applied when the visits are read,
/// so a change to the list needs no import. A source that does not name the site a visit came from says so.
#[utoipa::path(
    get,
    path = "/v1/projects/{projectId}/site-data/visits/answer-engines",
    operation_id = "listAnswerEngineVisits",
    params(("projectId" = Uuid, Path, description = "The project."), AnswerEngineVisitsQuery),
    responses((status = 200, description = "The visits from answer engines.", body = AnswerEngineVisitsView))
)]
pub(crate) async fn list_answer_engine_visits(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
    Query(query): Query<AnswerEngineVisitsQuery>,
) -> ApiResult<Json<AnswerEngineVisitsView>> {
    let range = range_asked(query.from.as_deref(), query.to.as_deref())?;
    let compare = compare_asked(query.compare.as_deref(), Some(Compare::Previous))?;
    let limit = query.limit.unwrap_or(USUAL_ROWS);
    if !(FEWEST_ROWS..=MOST_ROWS).contains(&limit) {
        return Err(refused("invalid_limit", "A page holds 25 to 1,000 rows.").into());
    }
    let opened = open(&cx, &caller, project).await?;
    let view = engine_visits(
        &cx,
        &opened,
        &AnswerEngines::built_in(),
        (range, compare),
        (limit, query.offset.unwrap_or(0)),
    )
    .await?;
    Ok(Json(view))
}

/// The visits from answer engines, summed by engine, by engine and landing page, and by day and engine.
#[derive(Default)]
struct EngineSums {
    totals: Both,
    per_engine: BTreeMap<String, Both>,
    per_page: BTreeMap<(String, String), Both>,
    /// The days of the range only.
    per_day: BTreeMap<(String, String), VisitSums>,
}

fn engine_sums(
    by_page: &[VisitPart],
    by_day: &[VisitPart],
    engines: &AnswerEngines,
    range: Days,
) -> EngineSums {
    let mut sums = EngineSums::default();
    for (engine, part) in from_engines(by_page, engines) {
        sums.totals.add(part);
        sums.per_engine
            .entry(engine.to_owned())
            .or_default()
            .add(part);
        let place = (engine.to_owned(), part.key.clone());
        sums.per_page.entry(place).or_default().add(part);
    }
    for (engine, part) in from_engines(by_day, engines) {
        let day = Day::parse(&part.key);
        let inside = day.is_some_and(|day| range.first <= day && day <= range.last);
        if inside {
            let place = (part.key.clone(), engine.to_owned());
            let kept = sums.per_day.entry(place).or_default();
            *kept = std::mem::take(kept).plus(&part.after);
        }
    }
    sums
}

/// The groups, the most sessions first, then by key.
fn by_most_sessions<K: Ord>(groups: BTreeMap<K, Both>) -> Vec<(K, Both)> {
    let mut rows: Vec<(K, Both)> = groups.into_iter().collect();
    rows.sort_by(|one, other| {
        let (mine, theirs) = (
            one.1.after.sessions_counted(),
            other.1.after.sessions_counted(),
        );
        theirs.cmp(&mine).then_with(|| one.0.cmp(&other.0))
    });
    rows
}

/// The visits from the engines of the list, in a range asked or the last 28 settled days, one page of landing pages.
pub(crate) async fn engine_visits(
    cx: &ModuleContext,
    opened: &Opened,
    engines: &AnswerEngines,
    (range, compare): (Option<Days>, Option<Compare>),
    (limit, offset): (u64, u64),
) -> ApiResult<AnswerEngineVisitsView> {
    let txn = cx.txn(&opened.scope).await?;
    let reading = visit_connections(&txn, opened).await?;
    let filter = VisitFilter {
        project: opened.id(),
        connections: reading.iter().map(|row| row.id).collect(),
        ..VisitFilter::default()
    };
    let range = visit_range(cx, &txn, range, &filter.connections).await?;
    let before = compare.map(|compare| compared(range, compare));
    let ranges = Ranges {
        after: range,
        before,
    };
    let by_page = parts(&txn, &filter, VisitKey::Page, ranges).await?;
    let by_day = parts(&txn, &filter, VisitKey::Day, ranges).await?;
    txn.rollback().await?;
    let tells = can_tell(cx, opened, &reading).await;
    let compared = before.is_some();
    let given = Given::of(
        from_engines(&by_page, engines).flat_map(|(_, part)| [&part.after, &part.before]),
    );
    let EngineSums {
        totals,
        per_engine,
        per_page,
        per_day,
    } = engine_sums(&by_page, &by_day, engines, range);
    let engine_rows = by_most_sessions(per_engine);
    let page_rows = by_most_sessions(per_page);
    let total_pages = u64::try_from(page_rows.len()).unwrap_or(u64::MAX);
    let skip = usize::try_from(offset).unwrap_or(usize::MAX);
    let take = usize::try_from(limit).unwrap_or(usize::MAX);
    let pages = page_rows
        .into_iter()
        .skip(skip)
        .take(take)
        .map(|((engine, page), both)| EnginePageView {
            engine,
            row: both.row(page, given, compared),
        });
    let days = per_day
        .into_iter()
        .map(|((day, engine), sums)| EngineDayView {
            day,
            engine,
            measures: measures_view(given, &sums),
        });
    Ok(AnswerEngineVisitsView {
        from: range.first.to_string(),
        to: range.last.to_string(),
        compare_from: before.map(|days| days.first.to_string()),
        compare_to: before.map(|days| days.last.to_string()),
        sources: reading.iter().map(|row| row.plugin_id.clone()).collect(),
        can_tell: tells,
        message: (!tells).then(|| CANNOT_TELL.to_owned()),
        given: given.names(),
        totals: totals.row("total".to_owned(), given, compared),
        engines: engine_rows
            .into_iter()
            .map(|(engine, both)| both.row(engine, given, compared))
            .collect(),
        pages: pages.collect(),
        total_pages,
        days: days.collect(),
    })
}

pub(crate) fn list_answer_engine_visits_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_answer_engine_visits"))
        .description("Read the visits to a project's site that came from answer engines, per engine, landing page and day, with the change against the days before. The engines are told by the host the visit came from.")
        .hints(ToolHints::reads())
}
