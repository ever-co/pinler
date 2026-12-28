// SPDX-License-Identifier: Apache-2.0
//! `research.data@1` without a database: the answers come from a file.
//!
//! The file holds the projects and runs a module would store, and what the module answers from them. The fake reads
//! runs, audits and pages of runs from the runs, and every figure from its part of the file as it is: it pages, filters
//! by what the question names, sorts and refuses as the module does, but it counts nothing again.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::span::Span;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use time::{Duration, OffsetDateTime};

use crate::{
    AnswerScope, AnswersAfterAsked, AnswersPage, AuditEvidence, AuditEvidenceAsked, AuditHeader,
    AuditHeadersAsked, AuditPage, AuditPageAsked, AuditScope, Bucket, BucketCount, CitedPage,
    CitedPageAsked, CitedPages, CitedPagesAsked, CitedSite, ClassifiedAnswer, ClassifiedAsked,
    CompletedRunsAsked, PageOwner, ProjectId, ProjectRanks, RankCounts, RankSpansAsked,
    ResearchData, Run, RunAsked, RunOrder, RunStatus, SiteReadings, SiteReadingsAsked,
    StoredAnswer, is_page_id, project_not_found, run_not_found, unknown_cursor,
};

/// The file of the built-in fake.
pub const SAMPLE: &str = include_str!("../../fixtures/research-data.json");

/// A project of the file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SampleProject {
    /// Its id.
    pub id: ProjectId,
    /// Its workspace.
    pub workspace: WorkspaceId,
    /// Its domain.
    pub domain: String,
}

/// What a module stores before the suite runs: the projects, their runs, and the moment the suite counts as now.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Sample {
    /// Now, for every window of time.
    #[serde(with = "time::serde::rfc3339")]
    pub now: OffsetDateTime,
    /// The projects.
    pub projects: Vec<SampleProject>,
    /// Their runs, each with its id, project, times and findings as stored.
    pub runs: Vec<Run>,
}

impl Sample {
    /// What a file holds.
    ///
    /// # Errors
    ///
    /// When the file is no description of stored research.
    pub fn read(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|error| error.to_string())
    }

    /// What the built-in file holds.
    #[must_use]
    pub fn built_in() -> Self {
        Self::read(SAMPLE).expect("the file of this crate")
    }
}

/// The first capture of a keyword that says where it stood, or that it was not there.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct RankReading {
    keyword: String,
    #[serde(with = "time::serde::rfc3339")]
    measured_at: OffsetDateTime,
    rank: Option<u32>,
}

/// Each keyword read in a span once, at its newest reading.
fn ranks_in(readings: &[RankReading], span: Span) -> Option<RankCounts> {
    let mut newest: BTreeMap<&str, &RankReading> = BTreeMap::new();
    for reading in readings.iter().filter(|one| span.holds(one.measured_at)) {
        let kept = newest.entry(&reading.keyword).or_insert(reading);
        if kept.measured_at < reading.measured_at {
            *kept = reading;
        }
    }
    let mut counts = RankCounts::default();
    for reading in newest.values() {
        counts.add(reading.rank);
    }
    (!newest.is_empty()).then_some(counts)
}

/// The answers of the file, by project.
#[derive(Debug, Default, Deserialize)]
struct Held {
    #[serde(default)]
    cited_sites: BTreeMap<ProjectId, Vec<CitedSite>>,
    #[serde(default)]
    site_readings: BTreeMap<ProjectId, Vec<SiteReadings>>,
    #[serde(default)]
    classified_answers: Vec<ClassifiedAnswer>,
    #[serde(default)]
    cited_pages: BTreeMap<ProjectId, Vec<CitedPage>>,
    #[serde(default)]
    answers: BTreeMap<ProjectId, Vec<StoredAnswer>>,
    #[serde(default)]
    ranks: BTreeMap<ProjectId, Vec<RankReading>>,
}

/// The service of `research.data@1` read from a file. A copy shares what it was asked.
#[derive(Debug, Clone)]
pub struct FakeResearchData {
    sample: Arc<Sample>,
    held: Arc<Held>,
    asked: Arc<Mutex<Vec<String>>>,
    broken: Arc<AtomicBool>,
}

impl FakeResearchData {
    /// The fake a file describes.
    ///
    /// # Errors
    ///
    /// When the file is no description of stored research and what it answers.
    pub fn from_file(text: &str) -> Result<Self, String> {
        let sample = Sample::read(text)?;
        let held: Held = serde_json::from_str(text).map_err(|error| error.to_string())?;
        Ok(Self {
            sample: Arc::new(sample),
            held: Arc::new(held),
            asked: Arc::default(),
            broken: Arc::default(),
        })
    }

    /// The built-in fake.
    #[must_use]
    pub fn sample() -> Self {
        Self::from_file(SAMPLE).expect("the file of this crate")
    }

    /// From now on every question about ranks fails, as one whose database does not answer.
    pub fn break_ranks(&self) {
        self.broken.store(true, Ordering::Relaxed);
    }

    /// What was asked, one line each: the operation and its input in JSON.
    #[must_use]
    pub fn asked(&self) -> Vec<String> {
        self.kept().clone()
    }

    fn kept(&self) -> MutexGuard<'_, Vec<String>> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn note(&self, operation: &str, input: &impl Serialize) {
        let json = serde_json::to_string(input).unwrap_or_default();
        self.kept().push(format!("{operation} {json}"));
    }

    /// The project when it belongs to the workspace of the call.
    fn project(&self, call: &Call, id: ProjectId) -> Answer<Result<&SampleProject, Problem>> {
        let workspace = call.scope()?.workspace();
        let found = self.sample.projects.iter().find(|one| one.id == id);
        let own = found.filter(|one| one.workspace == workspace);
        Ok(own.ok_or_else(project_not_found))
    }

    fn runs_of(&self, project: ProjectId) -> impl Iterator<Item = &Run> {
        self.sample
            .runs
            .iter()
            .filter(move |run| run.project == project)
    }

    fn audits_of(&self, project: ProjectId) -> Vec<AuditEvidence> {
        let audits = self.runs_of(project).filter_map(audit_of);
        let mut audits: Vec<AuditEvidence> = audits.collect();
        audits.sort_by_key(|one| std::cmp::Reverse((one.header.created_at, one.header.run)));
        audits
    }

    fn classified_of(&self, scope: &AnswerScope) -> Vec<ClassifiedAnswer> {
        let all = self.held.classified_answers.iter();
        let own = all.filter(|one| one.project == scope.project);
        let mut own: Vec<ClassifiedAnswer> = own.cloned().collect();
        own.sort_by(|one, other| {
            let newest = other.recorded_at.cmp(&one.recorded_at);
            newest.then_with(|| (one.run, one.position).cmp(&(other.run, other.position)))
        });
        own
    }
}

/// The text `->>` of the old database gives for a member: a text as it is, anything else in its JSON form.
fn as_text(input: &Map<String, Value>, member: &str) -> Option<String> {
    match input.get(member)? {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

/// Whether a member is missing or has one of these JSON types.
fn typed(input: &Map<String, Value>, member: &str, types: &[&str]) -> bool {
    let Some(value) = input.get(member) else {
        return true;
    };
    let name = match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    };
    types.contains(&name)
}

/// A run of the page audit as an audit, else nothing.
fn audit_of(run: &Run) -> Option<AuditEvidence> {
    let is_audit = run.provider == "page-audit" && run.capability == "audit";
    if !is_audit {
        return None;
    }
    let input = &run.input;
    let scope = AuditScope {
        snapshot: matches!(input.get("html"), Some(Value::String(_))),
        start: as_text(input, "url"),
        discovery: as_text(input, "discovery"),
        sitemap_url: as_text(input, "sitemapUrl"),
        page_limit: as_text(input, "maxPages"),
    };
    let texts = ["url", "html", "discovery", "sitemapUrl"];
    let texts_typed = texts.iter().all(|member| typed(input, member, &["string"]));
    let valid_types = texts_typed && typed(input, "maxPages", &["number", "string"]);
    let header = AuditHeader {
        run: run.id,
        created_at: run.created_at,
        completed_at: run.completed_at,
        series: run.series.clone(),
        status: run.status,
        scope,
        valid_types,
    };
    Some(AuditEvidence {
        header,
        observations: run.observations.clone(),
        recommendations: run.recommendations.clone(),
    })
}

/// A page of [`PageOwner::Other`] on a saved competitor site, or below one, is that competitor's.
fn with_saved_competitors(mut page: CitedPage, sites: &[String]) -> CitedPage {
    if page.owner != PageOwner::Other {
        return page;
    }
    let below = |site: &&String| page.site == **site || page.site.ends_with(&format!(".{site}"));
    if let Some(site) = sites.iter().find(below) {
        page.owner = PageOwner::Competitor;
        page.competitor = Some(site.clone());
    }
    page
}

fn page_order(one: &CitedPage, other: &CitedPage) -> std::cmp::Ordering {
    let most = (other.question_count, other.citations, other.last_cited_at);
    let most = most.cmp(&(one.question_count, one.citations, one.last_cited_at));
    most.then_with(|| one.url.cmp(&other.url))
}

fn skip_take<T>(items: Vec<T>, offset: u32, limit: u32) -> Vec<T> {
    let skipped = usize::try_from(offset).unwrap_or(usize::MAX);
    let taken = usize::try_from(limit).unwrap_or(usize::MAX);
    items.into_iter().skip(skipped).take(taken).collect()
}

#[async_trait]
impl ResearchData for FakeResearchData {
    async fn cited_sites(
        &self,
        call: &Call,
        project: ProjectId,
    ) -> Answer<Result<Vec<CitedSite>, Problem>> {
        self.note("cited-sites", &project);
        if let Err(problem) = self.project(call, project)? {
            return Ok(Err(problem));
        }
        let held = self.held.cited_sites.get(&project).cloned();
        let mut sites = held.unwrap_or_default();
        sites.sort_by(|one, other| {
            let most = other.citations.cmp(&one.citations);
            most.then_with(|| one.site.cmp(&other.site))
        });
        Ok(Ok(sites))
    }

    async fn site_readings(
        &self,
        call: &Call,
        asked: SiteReadingsAsked,
    ) -> Answer<Result<Vec<SiteReadings>, Problem>> {
        self.note("site-readings", &asked);
        if let Err(problem) = self.project(call, asked.project)? {
            return Ok(Err(problem));
        }
        let held = self.held.site_readings.get(&asked.project);
        let held: &[_] = held.map_or(&[], Vec::as_slice);
        let mut seen = BTreeSet::new();
        let each_once = asked.sites.iter().filter(|site| seen.insert(*site));
        let found = each_once.filter_map(|site| held.iter().find(|one| one.site == *site));
        Ok(Ok(found.cloned().collect()))
    }

    async fn classified_answers(
        &self,
        _: &Call,
        asked: ClassifiedAsked,
    ) -> Answer<Vec<ClassifiedAnswer>> {
        self.note("classified-answers", &asked);
        let mut found = Vec::new();
        for scope in &asked.scopes {
            let own = self.classified_of(scope).into_iter();
            let wanted = own.filter(|one| {
                let buckets = asked.buckets.as_ref();
                buckets.is_none_or(|buckets| buckets.contains(&one.bucket))
            });
            found.extend(wanted);
        }
        Ok(found)
    }

    async fn bucket_counts(&self, _: &Call, scopes: Vec<AnswerScope>) -> Answer<Vec<BucketCount>> {
        self.note("bucket-counts", &scopes);
        let mut counts = Vec::new();
        for scope in &scopes {
            let own = self.classified_of(scope);
            for bucket in Bucket::ALL {
                let count = own.iter().filter(|one| one.bucket == bucket).count() as u64;
                if count == 0 {
                    continue;
                }
                let project = scope.project;
                counts.push(BucketCount {
                    project,
                    bucket,
                    count,
                });
            }
        }
        Ok(counts)
    }

    async fn cited_pages(
        &self,
        call: &Call,
        asked: CitedPagesAsked,
    ) -> Answer<Result<CitedPages, Problem>> {
        self.note("cited-pages", &asked);
        if let Err(problem) = asked.check()? {
            return Ok(Err(problem));
        }
        if let Err(problem) = self.project(call, asked.project)? {
            return Ok(Err(problem));
        }
        let since = self.sample.now - Duration::days(i64::from(asked.days));
        let held = self.held.cited_pages.get(&asked.project).cloned();
        let held = held.unwrap_or_default().into_iter();
        let mut owned = held.map(|page| with_saved_competitors(page, &asked.competitor_sites));
        if let Some(id) = &asked.page_id {
            let found = owned.find(|page| page.page_id == *id);
            let pages: Vec<CitedPage> = found.into_iter().collect();
            let total = pages.len() as u64;
            return Ok(Ok(CitedPages { total, pages }));
        }
        let recent = owned.filter(|page| page.last_cited_at >= since);
        let wanted = recent.filter(|page| asked.owner.is_none_or(|owner| page.owner == owner));
        let mut pages: Vec<CitedPage> = wanted.collect();
        pages.sort_by(page_order);
        let total = pages.len() as u64;
        let pages = skip_take(pages, asked.offset, asked.limit);
        Ok(Ok(CitedPages { total, pages }))
    }

    async fn cited_page(
        &self,
        call: &Call,
        asked: CitedPageAsked,
    ) -> Answer<Result<Option<String>, Problem>> {
        self.note("cited-page", &asked);
        if let Err(problem) = self.project(call, asked.project)? {
            return Ok(Err(problem));
        }
        if !is_page_id(&asked.page_id) {
            return Ok(Ok(None));
        }
        let held = self.held.cited_pages.get(&asked.project);
        let held: &[_] = held.map_or(&[], Vec::as_slice);
        let found = held.iter().find(|page| page.page_id == asked.page_id);
        Ok(Ok(found.map(|page| page.url.clone())))
    }

    async fn completed_runs(
        &self,
        call: &Call,
        asked: CompletedRunsAsked,
    ) -> Answer<Result<Vec<Run>, Problem>> {
        self.note("completed-runs", &asked);
        asked.check()?;
        if let Err(problem) = self.project(call, asked.project)? {
            return Ok(Err(problem));
        }
        let completed = self.runs_of(asked.project);
        let completed = completed.filter(|run| run.status == RunStatus::Completed);
        let wanted = completed.filter(|run| asked.capabilities.contains(&run.capability));
        let mut runs: Vec<Run> = wanted.cloned().collect();
        runs.sort_by_key(|run| {
            let time = match asked.order {
                RunOrder::Completion => run.completed_at,
                RunOrder::Creation => Some(run.created_at),
            };
            std::cmp::Reverse((time, run.id))
        });
        Ok(Ok(skip_take(runs, 0, asked.limit)))
    }

    async fn run(&self, call: &Call, asked: RunAsked) -> Answer<Result<Run, Problem>> {
        self.note("run", &asked);
        if let Err(problem) = self.project(call, asked.project)? {
            return Ok(Err(problem));
        }
        let mut own = self.runs_of(asked.project);
        let found = own.find(|run| run.id == asked.run);
        Ok(found.cloned().ok_or_else(run_not_found))
    }

    async fn audit_headers(
        &self,
        call: &Call,
        asked: AuditHeadersAsked,
    ) -> Answer<Result<Vec<AuditHeader>, Problem>> {
        self.note("audit-headers", &asked);
        if let Err(problem) = asked.days.check() {
            return Ok(Err(problem));
        }
        if let Err(problem) = self.project(call, asked.project)? {
            return Ok(Err(problem));
        }
        let audits = self.audits_of(asked.project).into_iter();
        let headers = audits.map(|one| one.header);
        let on_days = headers.filter(|one| asked.days.holds(one.created_at));
        let wanted = on_days.filter(|one| {
            let series = asked.series.as_ref();
            series.is_none_or(|series| *series == one.series)
        });
        Ok(Ok(wanted.collect()))
    }

    async fn audit_page(
        &self,
        call: &Call,
        asked: AuditPageAsked,
    ) -> Answer<Result<AuditPage, Problem>> {
        self.note("audit-page", &asked);
        if let Err(problem) = asked.check()? {
            return Ok(Err(problem));
        }
        if let Err(problem) = self.project(call, asked.project)? {
            return Ok(Err(problem));
        }
        let audits = self.audits_of(asked.project).into_iter();
        let on_days = audits.filter(|one| asked.days.holds(one.header.created_at));
        let mut audits = skip_take(on_days.collect(), asked.offset, asked.limit + 1);
        let limit = usize::try_from(asked.limit).unwrap_or(usize::MAX);
        let has_more = audits.len() > limit;
        audits.truncate(limit);
        Ok(Ok(AuditPage { audits, has_more }))
    }

    async fn audit_evidence(
        &self,
        call: &Call,
        asked: AuditEvidenceAsked,
    ) -> Answer<Result<Vec<AuditEvidence>, Problem>> {
        self.note("audit-evidence", &asked);
        asked.check()?;
        if let Err(problem) = self.project(call, asked.project)? {
            return Ok(Err(problem));
        }
        let audits = self.audits_of(asked.project).into_iter();
        let wanted = audits.filter(|one| asked.runs.contains(&one.header.run));
        Ok(Ok(wanted.collect()))
    }

    async fn answers_after(
        &self,
        call: &Call,
        asked: AnswersAfterAsked,
    ) -> Answer<Result<AnswersPage, Problem>> {
        self.note("answers-after", &asked);
        let limit = asked.checked_limit()?;
        if let Err(problem) = self.project(call, asked.project)? {
            return Ok(Err(problem));
        }
        let held = self.held.answers.get(&asked.project);
        let held: &[_] = held.map_or(&[], Vec::as_slice);
        let start = match asked.cursor.as_deref() {
            None => 0,
            Some(cursor) => cursor.parse::<usize>().map_err(|_| unknown_cursor())?,
        };
        if start > held.len() {
            return Err(unknown_cursor());
        }
        let end = start.saturating_add(limit).min(held.len());
        let answers = held[start..end].to_vec();
        let page = AnswersPage {
            answers,
            cursor: end.to_string(),
            more: end < held.len(),
        };
        Ok(Ok(page))
    }

    async fn rank_spans(&self, call: &Call, asked: RankSpansAsked) -> Answer<Vec<ProjectRanks>> {
        self.note("rank-spans", &asked);
        asked.check()?;
        if self.broken.load(Ordering::Relaxed) {
            return Err(CallError::retry("unavailable", "the test broke the ranks"));
        }
        let mut found: Vec<ProjectRanks> = Vec::new();
        for project in asked.projects {
            let is_own = self.project(call, project)?.is_ok();
            let is_named = found.iter().any(|one| one.project == project);
            let Some(readings) = self
                .held
                .ranks
                .get(&project)
                .filter(|_| is_own && !is_named)
            else {
                continue;
            };
            let spans = asked.spans.iter().map(|span| ranks_in(readings, *span));
            let spans: Vec<Option<RankCounts>> = spans.collect();
            if spans.iter().any(Option::is_some) {
                found.push(ProjectRanks { project, spans });
            }
        }
        Ok(found)
    }
}
