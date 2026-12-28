// SPDX-License-Identifier: Apache-2.0
//! `site-data` in memory: a test says which rows each project holds, and the fake sums them as the module does.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::TEST_NOW;
use time::{Date, Duration};

use crate::figures::{
    DayRange, DaysKnown, MOST_ROWS, PageClick, PageClicks, PageClicksAsked, PageIndex, PagesAsked,
    ProjectSearch, SearchFilter, SearchGroup, SearchMeasures, SearchRow, SearchRows,
    SearchRowsAsked, SearchSpansAsked, SiteDataFigures, Summary, SummaryAsked, VisitGroup,
    VisitMeasures, VisitRow, VisitRows, VisitRowsAsked, check_limit, check_range,
    project_not_found,
};

/// One search row of one day, as a source gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchFact {
    /// The day.
    pub day: Date,
    /// The query.
    pub query: String,
    /// The full address of the page.
    pub page: String,
    /// The country.
    pub country: String,
    /// The device.
    pub device: String,
    /// The search type.
    pub search_type: String,
    /// The search engine.
    pub engine: String,
    /// Clicks.
    pub clicks: i64,
    /// Impressions.
    pub impressions: i64,
    /// The average position of the impressions.
    pub position: f64,
}

impl SearchFact {
    /// A row of the web search of `example` on a desktop in the United States.
    #[must_use]
    pub fn new(day: Date, query: &str, page: &str, clicks: i64, impressions: i64) -> Self {
        Self {
            day,
            query: query.to_owned(),
            page: page.to_owned(),
            country: "USA".to_owned(),
            device: "desktop".to_owned(),
            search_type: "web".to_owned(),
            engine: "example".to_owned(),
            clicks,
            impressions,
            position: 3.0,
        }
    }
}

/// The sessions of one landing page from one channel on one day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisitFact {
    /// The day.
    pub day: Date,
    /// The landing page.
    pub page: String,
    /// The channel.
    pub channel: String,
    /// Where the visits came from.
    pub source: Option<String>,
    /// Sessions.
    pub sessions: i64,
}

/// What one project holds.
#[derive(Debug, Clone, Default)]
struct Held {
    search: Vec<SearchFact>,
    /// The days no source read of its search rows.
    not_read: BTreeSet<Date>,
    visits: Vec<VisitFact>,
    brand: Vec<String>,
    index: BTreeMap<String, PageIndex>,
}

/// The service without a database. Every day is read whole unless a test says otherwise, and the default range is the
/// 28 days before the day it was made for. A copy shares the same projects.
#[derive(Debug, Clone)]
pub struct FakeSiteData {
    today: Date,
    projects: Arc<Mutex<BTreeMap<(WorkspaceId, ProjectId), Held>>>,
    broken: Arc<AtomicBool>,
}

impl Default for FakeSiteData {
    fn default() -> Self {
        Self::on(TEST_NOW.date())
    }
}

impl FakeSiteData {
    /// The service as it answers on this day.
    #[must_use]
    pub fn on(today: Date) -> Self {
        Self {
            today,
            projects: Arc::default(),
            broken: Arc::default(),
        }
    }

    /// From now on every question about spans fails, as one whose database does not answer.
    pub fn break_spans(&self) {
        self.broken.store(true, Ordering::Relaxed);
    }

    /// A project of this workspace without data.
    pub fn add(&self, workspace: WorkspaceId, project: ProjectId) {
        self.held().insert((workspace, project), Held::default());
    }

    /// Search rows, for a project added before.
    pub fn add_search(&self, workspace: WorkspaceId, project: ProjectId, facts: Vec<SearchFact>) {
        if let Some(held) = self.held().get_mut(&(workspace, project)) {
            held.search.extend(facts);
        }
    }

    /// Days whose search rows no source read, for a project added before.
    pub fn leave_out(&self, workspace: WorkspaceId, project: ProjectId, days: &[Date]) {
        if let Some(held) = self.held().get_mut(&(workspace, project)) {
            held.not_read.extend(days);
        }
    }

    /// Visits, for a project added before.
    pub fn add_visits(&self, workspace: WorkspaceId, project: ProjectId, facts: Vec<VisitFact>) {
        if let Some(held) = self.held().get_mut(&(workspace, project)) {
            held.visits.extend(facts);
        }
    }

    /// The terms that make a query a brand query, in lower case, for a project added before.
    pub fn set_brand(&self, workspace: WorkspaceId, project: ProjectId, terms: &[&str]) {
        if let Some(held) = self.held().get_mut(&(workspace, project)) {
            held.brand = terms.iter().map(|term| (*term).to_owned()).collect();
        }
    }

    /// What the last check of a page found, for a project added before.
    pub fn set_index(&self, workspace: WorkspaceId, project: ProjectId, state: PageIndex) {
        if let Some(held) = self.held().get_mut(&(workspace, project)) {
            held.index.insert(state.page.clone(), state);
        }
    }

    fn held(&self) -> MutexGuard<'_, BTreeMap<(WorkspaceId, ProjectId), Held>> {
        self.projects.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn key(call: &Call, project: ProjectId) -> Result<(WorkspaceId, ProjectId), Problem> {
        let workspace = call.workspace.as_ref().map(|one| one.id);
        let workspace = workspace.ok_or_else(project_not_found)?;
        Ok((workspace, project))
    }

    fn of(&self, call: &Call, project: ProjectId) -> Result<Held, Problem> {
        let key = Self::key(call, project)?;
        self.held().get(&key).cloned().ok_or_else(project_not_found)
    }

    fn range(&self, asked: Option<DayRange>) -> DayRange {
        asked.unwrap_or_else(|| {
            DayRange::new(
                self.today - Duration::days(28),
                self.today - Duration::days(1),
            )
        })
    }
}

/// The days just before a range, as many as it has.
fn before(range: DayRange) -> DayRange {
    let length = Duration::days(range.days());
    DayRange::new(range.from - length, range.to - length)
}

fn within(range: DayRange, day: Date) -> bool {
    (range.from..=range.to).contains(&day)
}

/// How many days of a range no source read.
fn not_read(held: &Held, range: DayRange) -> u32 {
    let missing = held.not_read.iter().filter(|day| within(range, **day));
    u32::try_from(missing.count()).unwrap_or(u32::MAX)
}

/// Clicks, impressions and the sum of the positions times the impressions.
#[derive(Debug, Clone, Copy, Default)]
struct Sums {
    clicks: i64,
    impressions: i64,
    weighted: f64,
}

impl Sums {
    fn add(&mut self, fact: &SearchFact) {
        self.clicks += fact.clicks;
        self.impressions += fact.impressions;
        #[expect(
            clippy::cast_precision_loss,
            reason = "made-up impressions of a test are far below 2^52"
        )]
        let impressions = fact.impressions as f64;
        self.weighted += fact.position * impressions;
    }

    fn measures(self) -> SearchMeasures {
        if self.impressions == 0 {
            return SearchMeasures {
                clicks: self.clicks,
                ..SearchMeasures::NONE
            };
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "made-up counts of a test are far below 2^52"
        )]
        let (clicks, impressions) = (self.clicks as f64, self.impressions as f64);
        let position = (self.weighted / impressions * 10.0).round() / 10.0;
        SearchMeasures {
            clicks: self.clicks,
            impressions: self.impressions,
            click_rate: Some(clicks / impressions),
            position: Some(position),
        }
    }
}

fn kept(fact: &SearchFact, filter: &SearchFilter, brand: &[String]) -> bool {
    let is = |wanted: Option<&String>, value: &str| wanted.is_none_or(|wanted| wanted == value);
    let query = filter
        .query
        .as_ref()
        .is_none_or(|text| fact.query.contains(text.as_str()));
    let page = filter
        .page
        .as_ref()
        .is_none_or(|text| fact.page.starts_with(text.as_str()));
    let names_brand = brand.iter().any(|term| fact.query.contains(term.as_str()));
    let of_brand = filter.brand.is_none_or(|wanted| wanted == names_brand);
    query
        && page
        && of_brand
        && is(filter.country.as_ref(), &fact.country)
        && is(filter.device.as_ref(), &fact.device)
        && is(filter.search_type.as_ref(), &fact.search_type)
        && is(filter.engine.as_ref(), &fact.engine)
}

fn search_key(fact: &SearchFact, group: SearchGroup) -> String {
    match group {
        SearchGroup::Day => fact.day.to_string(),
        SearchGroup::Query => fact.query.clone(),
        SearchGroup::Page => fact.page.clone(),
        SearchGroup::Country => fact.country.clone(),
        SearchGroup::Device => fact.device.clone(),
        SearchGroup::SearchType => fact.search_type.clone(),
    }
}

fn visit_key(fact: &VisitFact, group: VisitGroup) -> String {
    match group {
        VisitGroup::Day => fact.day.to_string(),
        VisitGroup::Page => fact.page.clone(),
        VisitGroup::Channel => fact.channel.clone(),
        VisitGroup::Source => fact.source.clone().unwrap_or_default(),
    }
}

fn limited(limit: u32) -> usize {
    usize::try_from(limit).unwrap_or(usize::MAX)
}

fn counted(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

fn search_totals(held: &Held, range: DayRange) -> Sums {
    let mut sums = Sums::default();
    for fact in held.search.iter().filter(|fact| within(range, fact.day)) {
        sums.add(fact);
    }
    sums
}

fn sessions(held: &Held, range: DayRange) -> VisitMeasures {
    let in_range = held.visits.iter().filter(|fact| within(range, fact.day));
    VisitMeasures {
        sessions: Some(in_range.map(|fact| fact.sessions).sum()),
        ..VisitMeasures::default()
    }
}

/// Each question answered in memory, refusals included.
impl FakeSiteData {
    fn search_rows_now(&self, call: &Call, asked: &SearchRowsAsked) -> Result<SearchRows, Problem> {
        check_range(asked.range.as_ref())?;
        check_limit(asked.limit)?;
        let held = self.of(call, asked.project)?;
        let range = self.range(asked.range);
        let mut totals = Sums::default();
        let mut groups: BTreeMap<String, Sums> = BTreeMap::new();
        let counted_rows = held
            .search
            .iter()
            .filter(|fact| within(range, fact.day) && kept(fact, &asked.filter, &held.brand));
        for fact in counted_rows {
            totals.add(fact);
            groups
                .entry(search_key(fact, asked.group))
                .or_default()
                .add(fact);
        }
        let mut rows: Vec<SearchRow> = groups
            .into_iter()
            .map(|(key, sums)| SearchRow {
                key,
                measures: sums.measures(),
            })
            .collect();
        rows.sort_by_key(|row| Reverse(row.measures.clicks));
        let total_rows = counted(rows.len());
        rows.truncate(limited(asked.limit));
        let days = u32::try_from(range.days()).unwrap_or(u32::MAX);
        let mut sources = Vec::new();
        if !held.search.is_empty() {
            sources.push("site-source-fake".to_owned());
        }
        Ok(SearchRows {
            range,
            sources,
            totals: totals.measures(),
            rows,
            total_rows,
            days: DaysKnown {
                days,
                not_read: not_read(&held, range),
                cut: 0,
            },
        })
    }

    fn visit_rows_now(&self, call: &Call, asked: &VisitRowsAsked) -> Result<VisitRows, Problem> {
        check_range(asked.range.as_ref())?;
        check_limit(asked.limit)?;
        let held = self.of(call, asked.project)?;
        let range = self.range(asked.range);
        let mut total = 0;
        let mut groups: BTreeMap<String, i64> = BTreeMap::new();
        let counted_visits = held.visits.iter().filter(|fact| {
            let page = asked
                .page
                .as_ref()
                .is_none_or(|page| fact.page.starts_with(page.as_str()));
            let channel = asked
                .channel
                .as_ref()
                .is_none_or(|channel| *channel == fact.channel);
            within(range, fact.day) && page && channel
        });
        for fact in counted_visits {
            total += fact.sessions;
            *groups.entry(visit_key(fact, asked.group)).or_default() += fact.sessions;
        }
        let mut rows: Vec<(String, i64)> = groups.into_iter().collect();
        rows.sort_by_key(|row| Reverse(row.1));
        let total_rows = counted(rows.len());
        rows.truncate(limited(asked.limit));
        let row = |(key, sessions): (String, i64)| VisitRow {
            key,
            measures: VisitMeasures {
                sessions: Some(sessions),
                ..VisitMeasures::default()
            },
        };
        let mut sources = Vec::new();
        if !held.visits.is_empty() {
            sources.push("site-source-fake".to_owned());
        }
        Ok(VisitRows {
            range,
            sources,
            totals: VisitMeasures {
                sessions: Some(total),
                ..VisitMeasures::default()
            },
            rows: rows.into_iter().map(row).collect(),
            total_rows,
        })
    }

    fn index_states_now(&self, call: &Call, asked: PagesAsked) -> Result<Vec<PageIndex>, Problem> {
        asked.check()?;
        let held = self.of(call, asked.project)?;
        let mut answered: Vec<PageIndex> = Vec::new();
        for page in asked.pages {
            if answered.iter().any(|one| one.page == page) {
                continue;
            }
            let known = held.index.get(&page).cloned();
            answered.push(known.unwrap_or_else(|| PageIndex::not_checked(page)));
        }
        Ok(answered)
    }

    fn inspect_now(&self, call: &Call, asked: PagesAsked) -> Result<Vec<PageIndex>, Problem> {
        asked.check()?;
        let key = Self::key(call, asked.project)?;
        let mut projects = self.held();
        let held = projects.get_mut(&key).ok_or_else(project_not_found)?;
        let mut answered: Vec<PageIndex> = Vec::new();
        for page in asked.pages {
            if answered.iter().any(|one| one.page == page) {
                continue;
            }
            let state = held
                .index
                .entry(page.clone())
                .or_insert_with(|| PageIndex::not_checked(page));
            state.waits = true;
            answered.push(state.clone());
        }
        Ok(answered)
    }

    fn page_clicks_now(&self, call: &Call, asked: &PageClicksAsked) -> Result<PageClicks, Problem> {
        check_range(asked.range.as_ref())?;
        let held = self.of(call, asked.project)?;
        let range = self.range(asked.range);
        let mut pages: BTreeMap<String, Sums> = BTreeMap::new();
        let under = held
            .search
            .iter()
            .filter(|fact| within(range, fact.day) && fact.page.starts_with(asked.prefix.as_str()));
        for fact in under {
            pages.entry(fact.page.clone()).or_default().add(fact);
        }
        let mut pages: Vec<PageClick> = pages
            .into_iter()
            .map(|(page, sums)| PageClick {
                page,
                clicks: sums.clicks,
                impressions: sums.impressions,
            })
            .collect();
        pages.sort_by_key(|page| Reverse(page.clicks));
        let most = limited(MOST_ROWS);
        let complete = pages.len() <= most;
        pages.truncate(most);
        Ok(PageClicks {
            range,
            pages,
            complete,
        })
    }

    fn search_spans_now(
        &self,
        call: &Call,
        asked: &SearchSpansAsked,
    ) -> Result<Vec<ProjectSearch>, Problem> {
        asked.check()?;
        let mut found: Vec<ProjectSearch> = Vec::new();
        for project in &asked.projects {
            let held = self.of(call, *project);
            let Some(held) = held.ok().filter(|held| !held.search.is_empty()) else {
                continue;
            };
            if found.iter().any(|one| one.project == *project) {
                continue;
            }
            let measured = |span: &DayRange| i64::from(not_read(&held, *span)) < span.days();
            let spans = asked.spans.iter().map(|span| {
                let sums = search_totals(&held, *span);
                measured(span).then(|| sums.measures())
            });
            found.push(ProjectSearch {
                project: *project,
                spans: spans.collect(),
            });
        }
        Ok(found)
    }

    fn summary_now(&self, call: &Call, asked: &SummaryAsked) -> Result<Summary, Problem> {
        check_range(asked.range.as_ref())?;
        let held = self.of(call, asked.project)?;
        let range = self.range(asked.range);
        let earlier = before(range);
        let search = (!held.search.is_empty()).then(|| {
            [
                search_totals(&held, range).measures(),
                search_totals(&held, earlier).measures(),
            ]
        });
        let visits =
            (!held.visits.is_empty()).then(|| [sessions(&held, range), sessions(&held, earlier)]);
        Ok(Summary {
            range,
            before: earlier,
            search,
            visits,
        })
    }
}

#[async_trait]
impl SiteDataFigures for FakeSiteData {
    async fn search_rows(
        &self,
        call: &Call,
        asked: SearchRowsAsked,
    ) -> Answer<Result<SearchRows, Problem>> {
        Ok(self.search_rows_now(call, &asked))
    }

    async fn visit_rows(
        &self,
        call: &Call,
        asked: VisitRowsAsked,
    ) -> Answer<Result<VisitRows, Problem>> {
        Ok(self.visit_rows_now(call, &asked))
    }

    async fn index_states(
        &self,
        call: &Call,
        asked: PagesAsked,
    ) -> Answer<Result<Vec<PageIndex>, Problem>> {
        Ok(self.index_states_now(call, asked))
    }

    async fn inspect(
        &self,
        call: &Call,
        asked: PagesAsked,
    ) -> Answer<Result<Vec<PageIndex>, Problem>> {
        Ok(self.inspect_now(call, asked))
    }

    async fn page_clicks(
        &self,
        call: &Call,
        asked: PageClicksAsked,
    ) -> Answer<Result<PageClicks, Problem>> {
        Ok(self.page_clicks_now(call, &asked))
    }

    async fn summary(&self, call: &Call, asked: SummaryAsked) -> Answer<Result<Summary, Problem>> {
        Ok(self.summary_now(call, &asked))
    }

    async fn search_spans(
        &self,
        call: &Call,
        asked: SearchSpansAsked,
    ) -> Answer<Result<Vec<ProjectSearch>, Problem>> {
        if self.broken.load(Ordering::Relaxed) {
            return Err(CallError::retry("unavailable", "the test broke the spans"));
        }
        Ok(self.search_spans_now(call, &asked))
    }
}
