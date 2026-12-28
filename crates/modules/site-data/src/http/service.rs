// SPDX-License-Identifier: Apache-2.0
//! `site-data.figures@1`: other modules read a project's own search and visit data the way the API reads it, so both
//! answer the same numbers.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiError, ApiResult};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_site_data_api::figures::{
    DayRange, DaysKnown, IndexStanding, MOST_ROWS, Money, PageClick, PageClicks, PageClicksAsked,
    PageIndex, PagesAsked, ProjectSearch, SearchFilter, SearchGroup, SearchMeasures, SearchRow,
    SearchRows, SearchRowsAsked, SearchSpansAsked, SiteDataFigures, Summary, SummaryAsked,
    VisitGroup, VisitMeasures, VisitRow, VisitRows, VisitRowsAsked, check_limit, check_range,
};
use ever_pinler_site_source_api::Day;

use super::index::{known, queue};
use super::search::{
    MeasuresView, SearchPerformanceQuery, SearchPerformanceView, read_performance,
};
use super::visits::{VisitMeasuresView, VisitsQuery, VisitsView, read_visits};
use super::{Opened, open_for};
use crate::domain::figures::Sums;
use crate::store::spans::{self, Spans};
use crate::tables::kinds::{AskedBy, IndexState};
use crate::tables::work::index_state;

/// The fewest rows a page of the API holds: a question for fewer reads this many and keeps the first.
const FEWEST_ROWS: u32 = 25;

/// The service of the module.
pub(crate) struct SiteDataService(pub(crate) ModuleContext);

/// A refusal stays the caller's to show; anything else is a failure worth another try.
fn settled<T>(read: ApiResult<T>) -> Answer<Result<T, Problem>> {
    let error: ApiError = match read {
        Ok(value) => return Ok(Ok(value)),
        Err(error) => error,
    };
    if error.problem.status < 500 {
        return Ok(Err(*error.problem));
    }
    let code = &error.problem.code;
    let log = error.log.unwrap_or_else(|| error.problem.message.clone());
    let failed = CallError::retry("not_read", format!("{code}: {log}"));
    Err(match error.retry_after {
        Some(seconds) => failed.wait(seconds),
        None => failed,
    })
}

fn range_of(from: &str, to: &str) -> ApiResult<DayRange> {
    let (Some(Day(from)), Some(Day(to))) = (Day::parse(from), Day::parse(to)) else {
        return Err(ApiError::internal(format!("a range of {from} to {to}")));
    };
    Ok(DayRange::new(from, to))
}

fn search_group(group: SearchGroup) -> &'static str {
    match group {
        SearchGroup::Day => "date",
        SearchGroup::Query => "query",
        SearchGroup::Page => "page",
        SearchGroup::Country => "country",
        SearchGroup::Device => "device",
        SearchGroup::SearchType => "search_type",
    }
}

fn visit_group(group: VisitGroup) -> &'static str {
    match group {
        VisitGroup::Day => "date",
        VisitGroup::Page => "page",
        VisitGroup::Channel => "channel",
        VisitGroup::Source => "source",
    }
}

/// The query of the API for a range, the most clicks first.
fn search_query(
    range: Option<DayRange>,
    filter: SearchFilter,
    limit: u32,
) -> SearchPerformanceQuery {
    let brand = filter
        .brand
        .map(|brand| if brand { "brand" } else { "not_brand" });
    SearchPerformanceQuery {
        from: range.map(|range| range.from.to_string()),
        to: range.map(|range| range.to.to_string()),
        query_match: filter.query.as_ref().map(|_| "contains".to_owned()),
        query: filter.query,
        page_match: filter.page.as_ref().map(|_| "starts_with".to_owned()),
        page: filter.page,
        country: filter.country,
        device: filter.device,
        search_type: filter.search_type,
        engine: filter.engine,
        brand: brand.map(str::to_owned),
        sort: Some("clicks".to_owned()),
        order: Some("desc".to_owned()),
        limit: Some(u64::from(limit.max(FEWEST_ROWS))),
        ..SearchPerformanceQuery::default()
    }
}

fn search_measures(view: &MeasuresView) -> SearchMeasures {
    SearchMeasures {
        clicks: view.clicks,
        impressions: view.impressions,
        click_rate: view.ctr,
        position: view.position,
    }
}

fn visit_measures(view: VisitMeasuresView) -> VisitMeasures {
    let money = |money: super::visits::MoneyView| Money {
        micros: money.micros,
        currency: money.currency,
    };
    VisitMeasures {
        sessions: view.sessions,
        users: view.users,
        key_events: view.key_events,
        revenue: view
            .revenue
            .map(|revenue| revenue.into_iter().map(money).collect()),
    }
}

fn page_index(page: String, state: Option<index_state::Model>) -> PageIndex {
    let Some(state) = state else {
        return PageIndex::not_checked(page);
    };
    let standing = match state.state {
        IndexState::Waiting => IndexStanding::NotChecked,
        IndexState::Indexed => IndexStanding::Indexed,
        IndexState::NotIndexed => IndexStanding::NotIndexed,
        IndexState::Failed => IndexStanding::Failed,
    };
    PageIndex {
        page,
        standing,
        waits: state.next_check_at.is_some(),
        verdict: state.verdict,
        coverage: state.coverage,
        reason: state.reason,
        last_crawl_at: state.last_crawl_at,
        checked_at: state.checked_at,
    }
}

async fn search_rows(
    cx: &ModuleContext,
    call: &Call,
    asked: SearchRowsAsked,
) -> ApiResult<SearchRows> {
    let opened = open_for(cx, call, asked.project).await?;
    let mut query = search_query(asked.range, asked.filter, asked.limit);
    query.group = Some(search_group(asked.group).to_owned());
    let view = read_performance(cx, &opened, &query).await?;
    let limit = usize::try_from(asked.limit).unwrap_or(usize::MAX);
    let rows = view.rows.iter().take(limit).map(|row| SearchRow {
        key: row.key.clone(),
        measures: search_measures(&row.measures),
    });
    Ok(SearchRows {
        range: range_of(&view.from, &view.to)?,
        totals: search_measures(&view.totals.measures),
        rows: rows.collect(),
        total_rows: view.total_rows,
        days: DaysKnown {
            days: view.days.days,
            not_read: view.days.not_read,
            cut: view.days.cut,
        },
        sources: view.sources,
    })
}

fn visits_query(range: Option<DayRange>, group: VisitGroup, limit: u32) -> VisitsQuery {
    VisitsQuery {
        from: range.map(|range| range.from.to_string()),
        to: range.map(|range| range.to.to_string()),
        group: Some(visit_group(group).to_owned()),
        sort: Some("sessions".to_owned()),
        order: Some("desc".to_owned()),
        limit: Some(u64::from(limit.max(FEWEST_ROWS))),
        ..VisitsQuery::default()
    }
}

async fn visit_rows(
    cx: &ModuleContext,
    call: &Call,
    asked: VisitRowsAsked,
) -> ApiResult<VisitRows> {
    let opened = open_for(cx, call, asked.project).await?;
    let mut query = visits_query(asked.range, asked.group, asked.limit);
    query.compare = Some("none".to_owned());
    query.page_match = asked.page.as_ref().map(|_| "starts_with".to_owned());
    query.page = asked.page;
    query.channel = asked.channel;
    let view = read_visits(cx, &opened, &query).await?;
    let limit = usize::try_from(asked.limit).unwrap_or(usize::MAX);
    let rows = view.rows.into_iter().take(limit).map(|row| VisitRow {
        key: row.key,
        measures: visit_measures(row.measures),
    });
    Ok(VisitRows {
        range: range_of(&view.from, &view.to)?,
        totals: visit_measures(view.totals.measures),
        rows: rows.collect(),
        total_rows: view.total_rows,
        sources: view.sources,
    })
}

async fn index_states(
    cx: &ModuleContext,
    call: &Call,
    asked: PagesAsked,
) -> ApiResult<Vec<PageIndex>> {
    let opened = open_for(cx, call, asked.project).await?;
    let found = known(cx, &opened, asked.pages).await?;
    Ok(found
        .into_iter()
        .map(|(page, state)| page_index(page, state))
        .collect())
}

async fn inspect(cx: &ModuleContext, call: &Call, asked: PagesAsked) -> ApiResult<Vec<PageIndex>> {
    let opened = open_for(cx, call, asked.project).await?;
    let queued = queue(cx, &opened, asked.pages, AskedBy::Module).await?;
    Ok(queued
        .states
        .into_iter()
        .map(|state| page_index(state.page.clone(), Some(state)))
        .collect())
}

async fn page_clicks(
    cx: &ModuleContext,
    call: &Call,
    asked: PageClicksAsked,
) -> ApiResult<PageClicks> {
    let opened = open_for(cx, call, asked.project).await?;
    let filter = SearchFilter {
        page: Some(asked.prefix),
        ..SearchFilter::default()
    };
    let mut query = search_query(asked.range, filter, MOST_ROWS);
    query.group = Some(search_group(SearchGroup::Page).to_owned());
    let view = read_performance(cx, &opened, &query).await?;
    let shown = u64::try_from(view.rows.len()).unwrap_or(u64::MAX);
    let complete = view.total_rows <= shown && view.days.cut == 0;
    let pages = view.rows.iter().map(|row| PageClick {
        page: row.key.clone(),
        clicks: row.measures.clicks,
        impressions: row.measures.impressions,
    });
    Ok(PageClicks {
        range: range_of(&view.from, &view.to)?,
        pages: pages.collect(),
        complete,
    })
}

/// The search figures of a range beside the days just before it.
async fn compared_search(
    cx: &ModuleContext,
    opened: &Opened,
    range: Option<DayRange>,
) -> ApiResult<SearchPerformanceView> {
    let mut query = search_query(range, SearchFilter::default(), FEWEST_ROWS);
    query.group = Some(search_group(SearchGroup::Device).to_owned());
    query.compare = Some("previous".to_owned());
    read_performance(cx, opened, &query).await
}

/// The visits of a range beside the days just before it.
async fn compared_visits(
    cx: &ModuleContext,
    opened: &Opened,
    range: Option<DayRange>,
) -> ApiResult<VisitsView> {
    let mut query = visits_query(range, VisitGroup::Channel, FEWEST_ROWS);
    query.compare = Some("previous".to_owned());
    read_visits(cx, opened, &query).await
}

async fn summary(cx: &ModuleContext, call: &Call, asked: SummaryAsked) -> ApiResult<Summary> {
    let opened = open_for(cx, call, asked.project).await?;
    let search = compared_search(cx, &opened, asked.range).await?;
    let searched = !search.sources.is_empty();
    let range = match asked.range {
        Some(range) => range,
        None if searched => range_of(&search.from, &search.to)?,
        None => {
            let visits = compared_visits(cx, &opened, None).await?;
            range_of(&visits.from, &visits.to)?
        }
    };
    let visits = compared_visits(cx, &opened, Some(range)).await?;
    let before = match (&visits.compare_from, &visits.compare_to) {
        (Some(from), Some(to)) => range_of(from, to)?,
        _ => return Err(ApiError::internal("visits without the days before")),
    };
    let search = searched.then(|| {
        let before = search.totals.before.as_ref().map(search_measures);
        [
            search_measures(&search.totals.measures),
            before.unwrap_or(SearchMeasures::NONE),
        ]
    });
    let given = !visits.sources.is_empty();
    let totals = visits.totals;
    let visits = given.then(|| {
        let before = totals.before.map_or_default(visit_measures);
        [visit_measures(totals.measures), before]
    });
    Ok(Summary {
        range,
        before,
        search,
        visits,
    })
}

/// The sums of several projects over spans of days. The workspace of the call says which projects count, so no other
/// module is asked for each of them.
async fn search_spans(
    cx: &ModuleContext,
    call: &Call,
    asked: SearchSpansAsked,
) -> ApiResult<Vec<ProjectSearch>> {
    let whole = asked.check()?;
    let projects: Vec<_> = asked.projects.iter().map(|project| project.0).collect();
    let spans = Spans {
        starts: asked.spans.iter().map(|span| span.from).collect(),
        last: whole.to,
    };
    let txn = cx.txn(&call.scope()?).await?;
    let mut sums = spans::search_sums(&txn, &projects, &spans).await?;
    txn.rollback().await?;
    let measured = |sums: Option<Sums>| sums.map(|sums| search_measures(&MeasuresView::from(sums)));
    let found = asked.projects.into_iter().filter_map(|project| {
        let spans = sums.remove(&project.0)?;
        Some(ProjectSearch {
            project,
            spans: spans.into_iter().map(measured).collect(),
        })
    });
    Ok(found.collect())
}

#[async_trait]
impl SiteDataFigures for SiteDataService {
    async fn search_rows(
        &self,
        call: &Call,
        asked: SearchRowsAsked,
    ) -> Answer<Result<SearchRows, Problem>> {
        if let Err(problem) = check_range(asked.range.as_ref()).and(check_limit(asked.limit)) {
            return Ok(Err(problem));
        }
        settled(search_rows(&self.0, call, asked).await)
    }

    async fn visit_rows(
        &self,
        call: &Call,
        asked: VisitRowsAsked,
    ) -> Answer<Result<VisitRows, Problem>> {
        if let Err(problem) = check_range(asked.range.as_ref()).and(check_limit(asked.limit)) {
            return Ok(Err(problem));
        }
        settled(visit_rows(&self.0, call, asked).await)
    }

    async fn index_states(
        &self,
        call: &Call,
        asked: PagesAsked,
    ) -> Answer<Result<Vec<PageIndex>, Problem>> {
        if let Err(problem) = asked.check() {
            return Ok(Err(problem));
        }
        settled(index_states(&self.0, call, asked).await)
    }

    async fn inspect(
        &self,
        call: &Call,
        asked: PagesAsked,
    ) -> Answer<Result<Vec<PageIndex>, Problem>> {
        if let Err(problem) = asked.check() {
            return Ok(Err(problem));
        }
        settled(inspect(&self.0, call, asked).await)
    }

    async fn page_clicks(
        &self,
        call: &Call,
        asked: PageClicksAsked,
    ) -> Answer<Result<PageClicks, Problem>> {
        if let Err(problem) = check_range(asked.range.as_ref()) {
            return Ok(Err(problem));
        }
        settled(page_clicks(&self.0, call, asked).await)
    }

    async fn summary(&self, call: &Call, asked: SummaryAsked) -> Answer<Result<Summary, Problem>> {
        if let Err(problem) = check_range(asked.range.as_ref()) {
            return Ok(Err(problem));
        }
        settled(summary(&self.0, call, asked).await)
    }

    async fn search_spans(
        &self,
        call: &Call,
        asked: SearchSpansAsked,
    ) -> Answer<Result<Vec<ProjectSearch>, Problem>> {
        settled(search_spans(&self.0, call, asked).await)
    }
}
