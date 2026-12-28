// SPDX-License-Identifier: Apache-2.0
//! The three routes of the audit history, as a view of crawls: the list of audits of a project, the comparison of two,
//! and the campaign of every audit with the same scope. They take the query they always took and refuse it with the
//! same sentences, in the same order.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use axum::Json;
use axum::extract::{RawQuery, State};
use ever_pinler_audits_api::CompletedAudit;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::{ApiResult, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_stable_json::sha256;
use sea_orm::QuerySelect;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, ExprTrait};
use serde::Serialize;
use serde_json::json;
use time::macros::format_description;
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::crawls::{self, Plan};
use crate::finish::READ;
use crate::http::{book_of, domain_of, scope_of};
use crate::old_query::{Asked, id};
use crate::tables::crawl::{self, State as CrawlState};
use crate::tables::issue::Change;
use crate::tables::{issue, page};

const UNAVAILABLE_RUN: &str = "Audit run unavailable for this project.";
const NOT_COMPLETED: &str = "Both audits must be completed.";
const NOT_IN_ORDER: &str = "Select an earlier baseline and a later audit.";
const OTHER_SCOPE: &str = "These audit runs have different recorded scopes.";
const LIMIT_REACHED: &str = "Page limit reached.";
const STOPPED: &str = "The crawl was stopped before its end.";
const NO_BASELINE_PAGE: &str = "Baseline HTML coverage is unavailable for this page.";
const NO_CURRENT_PAGE: &str = "Current HTML coverage is unavailable for this page.";

/// What an audit covered: where it began, how it found pages, how many it could read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AuditScope {
    start_url: String,
    /// `sitemaps` or `links`.
    discovery: &'static str,
    page_limit: Option<u32>,
    sitemap_url: Option<String>,
    series: Option<String>,
}

impl AuditScope {
    fn of(crawl: &crawl::Model) -> Option<Self> {
        let plan: Plan = serde_json::from_value(crawl.plan.clone()).ok()?;
        Some(Self {
            start_url: plan.start.to_string(),
            discovery: if plan.reads_sitemaps {
                "sitemaps"
            } else {
                "links"
            },
            page_limit: Some(plan.most_pages),
            sitemap_url: None,
            series: None,
        })
    }
}

/// One audit, as the history lists it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AuditSummary {
    id: Uuid,
    created_at: String,
    /// `running`, `completed` or `failed`.
    status: &'static str,
    scope: AuditScope,
    /// `unavailable`, `partial` or `recorded-scope`.
    coverage: &'static str,
    reasons: Vec<&'static str>,
    inspected: Option<u32>,
    unavailable: Option<u32>,
    remaining: Option<u32>,
    findings: Option<i32>,
}

/// A page of the history.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AuditHistory {
    limit: u64,
    offset: u64,
    has_more: bool,
    items: Vec<AuditSummary>,
}

/// One finding of a page in two audits.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FindingChange {
    key: String,
    title: String,
    /// `both`, `no-longer-reported`, `newly-reported` or `unknown`.
    state: &'static str,
    reason: Option<&'static str>,
    baseline_evidence: Vec<i32>,
    current_evidence: Vec<i32>,
}

/// One address in two audits.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PageChange {
    url: String,
    /// `inspected`, `unavailable`, `discovered` or `unobserved`.
    baseline: &'static str,
    current: &'static str,
    findings: Vec<FindingChange>,
}

/// Two audits compared page by page.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AuditComparison {
    baseline: AuditSummary,
    current: AuditSummary,
    limit: u64,
    offset: u64,
    total_pages: usize,
    pages: Vec<PageChange>,
}

/// The counts of one audit of a campaign against the audit before it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CampaignComparison {
    baseline_run_id: Uuid,
    comparable_pages: usize,
    newly_reported: Option<usize>,
    no_longer_reported: Option<usize>,
    unknown: usize,
}

/// One audit of a campaign.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CampaignItem {
    run_id: Uuid,
    created_at: String,
    status: &'static str,
    inspected_pages: Option<u32>,
    finding_count: Option<i32>,
    coverage: &'static str,
    comparison: Option<CampaignComparison>,
}

/// The audits with the scope of the anchor.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AuditCampaign {
    anchor_run_id: Uuid,
    scope: AuditScope,
    limit: u64,
    offset: u64,
    has_more: bool,
    items: Vec<CampaignItem>,
}

/// A time with milliseconds and `Z`, as the history always wrote it.
fn millis(at: OffsetDateTime) -> String {
    let format =
        format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z");
    let at = at.to_offset(time::UtcOffset::UTC);
    at.format(&format).unwrap_or_default()
}

fn milliseconds(at: OffsetDateTime) -> i128 {
    at.unix_timestamp_nanos() / 1_000_000
}

fn is_completed(crawl: &crawl::Model) -> bool {
    matches!(crawl.state, CrawlState::Done | CrawlState::Stopped)
}

fn status_of(crawl: &crawl::Model) -> &'static str {
    match crawl.state {
        CrawlState::Running | CrawlState::Paused | CrawlState::Stopping => "running",
        CrawlState::Done | CrawlState::Stopped => "completed",
        CrawlState::Failed => "failed",
    }
}

/// How the history names the state of a page in one audit.
fn page_state(outcome: Option<&str>) -> &'static str {
    match outcome {
        None => "unobserved",
        Some(READ) => "inspected",
        Some("no_answer" | "refused") => "unavailable",
        Some(_) => "discovered",
    }
}

/// What one crawl holds for the history: its pages by address and its findings by address.
struct Archive {
    outcomes: BTreeMap<String, (String, i32)>,
    findings: HashMap<String, Vec<issue::Model>>,
}

impl Archive {
    async fn of(txn: &TenantTxn, crawl: Uuid) -> Result<Self, DbErr> {
        let workspace = txn.scope().workspace().uuid();
        let pages = page::Entity::find()
            .filter(page::Column::WorkspaceId.eq(workspace))
            .filter(page::Column::CrawlId.eq(crawl))
            .all(txn.conn())
            .await?;
        let outcomes = pages
            .into_iter()
            .map(|page| (page.address, (page.outcome, page.place)))
            .collect();
        let issues = issue::Entity::find()
            .filter(issue::Column::WorkspaceId.eq(workspace))
            .filter(issue::Column::CrawlId.eq(crawl))
            .filter(issue::Column::Change.ne(Change::Fixed))
            .all(txn.conn())
            .await?;
        let mut findings: HashMap<String, Vec<issue::Model>> = HashMap::new();
        for found in issues {
            findings
                .entry(found.address.clone())
                .or_default()
                .push(found);
        }
        Ok(Self { outcomes, findings })
    }

    fn state(&self, address: &str) -> &'static str {
        page_state(
            self.outcomes
                .get(address)
                .map(|(outcome, _)| outcome.as_str()),
        )
    }

    fn counts(&self) -> PageCounts {
        let mut counts = PageCounts::default();
        for (outcome, _) in self.outcomes.values() {
            counts.add(outcome, 1);
        }
        counts
    }

    fn keys(&self, address: &str) -> BTreeSet<&str> {
        let found = self.findings.get(address).into_iter().flatten();
        found.map(|issue| issue.key.as_str()).collect()
    }
}

/// The pages of an audit the history counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct PageCounts {
    inspected: u32,
    unavailable: u32,
}

impl PageCounts {
    fn add(&mut self, outcome: &str, pages: i64) {
        let pages = u32::try_from(pages).unwrap_or(u32::MAX);
        match page_state(Some(outcome)) {
            "inspected" => self.inspected = self.inspected.saturating_add(pages),
            "unavailable" => self.unavailable = self.unavailable.saturating_add(pages),
            _ => {}
        }
    }

    /// The counts of several crawls at once, by outcome in the database: no page is read.
    async fn of(txn: &TenantTxn, crawls: &[Uuid]) -> Result<HashMap<Uuid, Self>, DbErr> {
        let rows: Vec<(Uuid, String, i64)> = page::Entity::find()
            .select_only()
            .column(page::Column::CrawlId)
            .column(page::Column::Outcome)
            .column_as(Expr::col(page::Column::Place).count(), "pages")
            .filter(page::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
            .filter(page::Column::CrawlId.is_in(crawls.iter().copied()))
            .group_by(page::Column::CrawlId)
            .group_by(page::Column::Outcome)
            .into_tuple()
            .all(txn.conn())
            .await?;
        let mut counts: HashMap<Uuid, Self> = HashMap::new();
        for (crawl, outcome, pages) in rows {
            counts.entry(crawl).or_default().add(&outcome, pages);
        }
        Ok(counts)
    }
}

fn summary_of(crawl: &crawl::Model, counts: PageCounts) -> AuditSummary {
    let cut = crawl.is_cut;
    let completed = is_completed(crawl);
    let unavailable = counts.unavailable;
    let mut reasons = Vec::new();
    if completed && cut {
        reasons.push(LIMIT_REACHED);
    }
    if crawl.state == CrawlState::Stopped {
        reasons.push(STOPPED);
    }
    let coverage = if !completed {
        "unavailable"
    } else if !reasons.is_empty() || unavailable > 0 {
        "partial"
    } else {
        "recorded-scope"
    };
    let remaining = (!cut).then(|| u32::try_from(crawl.waiting).unwrap_or(0));
    AuditSummary {
        id: crawl.id,
        created_at: millis(crawl.created_at),
        status: status_of(crawl),
        scope: AuditScope::of(crawl).unwrap_or(AuditScope {
            start_url: crawl.start.clone(),
            discovery: "links",
            page_limit: None,
            sitemap_url: None,
            series: None,
        }),
        coverage,
        reasons,
        inspected: completed.then_some(counts.inspected),
        unavailable: completed.then_some(unavailable),
        remaining,
        findings: completed.then(|| crawl.errors + crawl.warnings + crawl.notices),
    }
}

fn in_dates(crawl: &crawl::Model, from: Option<Date>, to: Option<Date>) -> bool {
    let day = crawl.created_at.to_offset(time::UtcOffset::UTC).date();
    from.is_none_or(|from| day >= from) && to.is_none_or(|to| day <= to)
}

/// The crawls of a project, newest first, then by id, without their large columns.
async fn of_project(txn: &TenantTxn, project: Uuid) -> Result<Vec<crawl::Model>, DbErr> {
    let mut found = crawls::listed(txn, Some(project)).all(txn.conn()).await?;
    found.sort_by_key(|crawl| std::cmp::Reverse((crawl.created_at, crawl.id)));
    Ok(found)
}

fn page_of<T>(items: Vec<T>, limit: u64, offset: u64) -> (Vec<T>, bool) {
    let offset = usize::try_from(offset).unwrap_or(usize::MAX);
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let mut rest = items.into_iter().skip(offset);
    let page: Vec<T> = rest.by_ref().take(limit).collect();
    let more = rest.next().is_some();
    (page, more)
}

/// List a project's saved audits
///
/// Newest first. `from` and `to` are calendar days in UTC, both included.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/audit-history",
    operation_id = "listAuditHistory",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("from" = Option<Date>, Query, description = "The first day, YYYY-MM-DD in UTC."),
        ("to" = Option<Date>, Query, description = "The last day, YYYY-MM-DD in UTC."),
        ("limit" = Option<u32>, Query, minimum = 1, maximum = 50, description = "From 1 to 50, 10 when left out."),
        ("offset" = Option<u64>, Query, description = "Audits before the first one.")
    ),
    responses((status = 200, description = "A page of audits.", body = AuditHistory))
)]
pub(crate) async fn list_audit_history(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<String>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<AuditHistory>> {
    let project = id(&project)?;
    let asked = Asked::of(raw.as_deref());
    let (limit, offset) = asked.paging()?;
    domain_of(&cx, &caller, project).await?;
    let (from, to) = asked.dates()?;
    let txn = cx.txn(&scope_of(&caller)).await?;
    let found = of_project(&txn, project).await?;
    let found: Vec<crawl::Model> = found
        .into_iter()
        .filter(|crawl| in_dates(crawl, from, to))
        .collect();
    let (page, has_more) = page_of(found, limit, offset);
    let ids: Vec<Uuid> = page.iter().map(|crawl| crawl.id).collect();
    let counts = PageCounts::of(&txn, &ids).await?;
    let items = page
        .iter()
        .map(|crawl| summary_of(crawl, counts.get(&crawl.id).copied().unwrap_or_default()))
        .collect();
    Ok(Json(AuditHistory {
        limit,
        offset,
        has_more,
        items,
    }))
}

async fn run_of(txn: &TenantTxn, project: Uuid, run: Uuid) -> ApiResult<crawl::Model> {
    let found = crawls::find(txn, run).await?;
    let found = found.filter(|crawl| crawl.project_id == Some(project));
    found.ok_or_else(|| Problem::not_found(UNAVAILABLE_RUN).into())
}

/// Those of the audits that belong to a project and completed, the oldest first.
pub(crate) async fn completed(
    txn: &TenantTxn,
    project: Uuid,
    audits: Vec<Uuid>,
) -> Result<Vec<CompletedAudit>, DbErr> {
    let found = crawls::listed(txn, Some(project))
        .filter(crawl::Column::Id.is_in(audits))
        .all(txn.conn())
        .await?;
    let oldest_first = found.iter().rev().filter(|crawl| is_completed(crawl));
    let audits = oldest_first.filter_map(|crawl| {
        Some(CompletedAudit {
            id: crawl.id,
            created_at: crawl.created_at,
            scope: sha256(&json!(AuditScope::of(crawl)?)),
        })
    });
    Ok(audits.collect())
}

/// The findings of one address in two audits.
fn findings_of(
    address: &str,
    baseline: &Archive,
    current: &Archive,
    titles: &HashMap<String, String>,
) -> Vec<FindingChange> {
    let before = baseline.keys(address);
    let now = current.keys(address);
    let place = |archive: &Archive| archive.outcomes.get(address).map(|(_, place)| *place);
    let (before_state, now_state) = (baseline.state(address), current.state(address));
    let rule_of = |key: &str| key.split(' ').next().unwrap_or_default().to_owned();
    let all: BTreeSet<&str> = before.union(&now).copied().collect();
    all.into_iter()
        .map(|key| {
            let (in_before, in_now) = (before.contains(key), now.contains(key));
            let (state, reason) = match (in_before, in_now) {
                (true, true) => ("both", None),
                (true, false) if now_state == "inspected" => ("no-longer-reported", None),
                (true, false) => ("unknown", Some(NO_CURRENT_PAGE)),
                (false, _) if before_state == "inspected" => ("newly-reported", None),
                (false, _) => ("unknown", Some(NO_BASELINE_PAGE)),
            };
            let rule = rule_of(key);
            FindingChange {
                key: key.to_owned(),
                title: titles.get(&rule).cloned().unwrap_or(rule),
                state,
                reason,
                baseline_evidence: place(baseline).filter(|_| in_before).into_iter().collect(),
                current_evidence: place(current).filter(|_| in_now).into_iter().collect(),
            }
        })
        .collect()
}

/// Compare two audits of the same scope
///
/// One entry per address of either audit, in the order of the addresses, with the state of the page in each audit and
/// the findings of both.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/audit-history/{baselineId}/compare/{currentId}",
    operation_id = "compareAuditHistory",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("baselineId" = Uuid, Path, description = "The earlier audit."),
        ("currentId" = Uuid, Path, description = "The later audit."),
        ("limit" = Option<u32>, Query, minimum = 1, maximum = 50, description = "Pages, from 1 to 50, 10 when left out."),
        ("offset" = Option<u64>, Query, description = "Pages before the first one.")
    ),
    responses((status = 200, description = "Both audits and a page of addresses.", body = AuditComparison))
)]
pub(crate) async fn compare_audit_history(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((project, baseline, current)): Path<(String, String, String)>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<AuditComparison>> {
    let project = id(&project)?;
    let (baseline, current) = (id(&baseline)?, id(&current)?);
    let (limit, offset) = Asked::of(raw.as_deref()).paging()?;
    domain_of(&cx, &caller, project).await?;
    let txn = cx.txn(&scope_of(&caller)).await?;
    let before = run_of(&txn, project, baseline).await?;
    let now = run_of(&txn, project, current).await?;
    if !is_completed(&before) || !is_completed(&now) {
        return Err(Problem::conflict("not_completed", NOT_COMPLETED).into());
    }
    if milliseconds(before.created_at) >= milliseconds(now.created_at) {
        return Err(Problem::conflict("not_in_order", NOT_IN_ORDER).into());
    }
    if AuditScope::of(&before) != AuditScope::of(&now) {
        return Err(Problem::conflict("other_scope", OTHER_SCOPE).into());
    }
    let baseline_archive = Archive::of(&txn, before.id).await?;
    let current_archive = Archive::of(&txn, now.id).await?;
    txn.rollback().await?;
    let titles = titles(&cx, &caller).await?;
    let addresses: BTreeSet<&String> = baseline_archive
        .outcomes
        .keys()
        .chain(current_archive.outcomes.keys())
        .collect();
    let total_pages = addresses.len();
    let (shown, _) = page_of(addresses.into_iter().collect(), limit, offset);
    let pages = shown
        .into_iter()
        .map(|address| PageChange {
            url: address.clone(),
            baseline: baseline_archive.state(address),
            current: current_archive.state(address),
            findings: findings_of(address, &baseline_archive, &current_archive, &titles),
        })
        .collect();
    Ok(Json(AuditComparison {
        baseline: summary_of(&before, baseline_archive.counts()),
        current: summary_of(&now, current_archive.counts()),
        limit,
        offset,
        total_pages,
        pages,
    }))
}

async fn titles(cx: &ModuleContext, caller: &Principal) -> ApiResult<HashMap<String, String>> {
    let book = book_of(cx, caller).await?;
    Ok(book
        .into_iter()
        .map(|(id, rule)| (id, rule.title))
        .collect())
}

/// The archives a campaign compares, each read once.
#[derive(Default)]
struct Archives(HashMap<Uuid, Archive>);

impl Archives {
    async fn load(&mut self, txn: &TenantTxn, crawls: &[Uuid]) -> Result<(), DbErr> {
        for crawl in crawls {
            if !self.0.contains_key(crawl) {
                self.0.insert(*crawl, Archive::of(txn, *crawl).await?);
            }
        }
        Ok(())
    }
}

/// The counts of an audit against the one before it.
fn campaign_comparison(
    baseline: &crawl::Model,
    before: &Archive,
    now: &Archive,
) -> CampaignComparison {
    let comparable: Vec<&String> = now
        .outcomes
        .keys()
        .filter(|address| now.state(address) == "inspected" && before.state(address) == "inspected")
        .collect();
    let (mut newly, mut gone) = (0, 0);
    for address in &comparable {
        let (was, is) = (before.keys(address), now.keys(address));
        newly += is.difference(&was).count();
        gone += was.difference(&is).count();
    }
    let comparable_set: BTreeSet<&String> = comparable.iter().copied().collect();
    let elsewhere = |archive: &Archive| {
        let found = archive
            .findings
            .iter()
            .filter(|(address, _)| !comparable_set.contains(address));
        found.map(|(_, issues)| issues.len()).sum::<usize>()
    };
    let some = !comparable.is_empty();
    CampaignComparison {
        baseline_run_id: baseline.id,
        comparable_pages: comparable.len(),
        newly_reported: some.then_some(newly),
        no_longer_reported: some.then_some(gone),
        unknown: elsewhere(before) + elsewhere(now),
    }
}

/// Read the campaign of an audit
///
/// Every audit with the scope of the anchor, newest first. A completed one is compared with the newest earlier
/// completed audit of the campaign inside the dates.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/audit-campaign",
    operation_id = "getAuditCampaign",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("anchorRunId" = Uuid, Query, description = "The audit whose scope makes the campaign."),
        ("from" = Option<Date>, Query, description = "The first day, YYYY-MM-DD in UTC."),
        ("to" = Option<Date>, Query, description = "The last day, YYYY-MM-DD in UTC."),
        ("limit" = Option<u32>, Query, minimum = 1, maximum = 50, description = "From 1 to 50, 10 when left out."),
        ("offset" = Option<u64>, Query, description = "Audits before the first one.")
    ),
    responses((status = 200, description = "A page of the campaign.", body = AuditCampaign))
)]
pub(crate) async fn get_audit_campaign(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<String>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<AuditCampaign>> {
    let asked = Asked::of(raw.as_deref());
    let anchor = asked.anchor()?;
    let project = id(&project)?;
    let (limit, offset) = asked.paging()?;
    domain_of(&cx, &caller, project).await?;
    let (from, to) = asked.dates()?;
    let txn = cx.txn(&scope_of(&caller)).await?;
    let anchor = run_of(&txn, project, anchor).await?;
    let scope = AuditScope::of(&anchor);
    let campaign: Vec<crawl::Model> = of_project(&txn, project)
        .await?
        .into_iter()
        .filter(|crawl| AuditScope::of(crawl) == scope && in_dates(crawl, from, to))
        .collect();
    let completed: Vec<&crawl::Model> = campaign
        .iter()
        .filter(|crawl| is_completed(crawl))
        .collect();
    let (page, has_more) = page_of(campaign.clone(), limit, offset);
    let mut items = Vec::with_capacity(page.len());
    let mut archives = Archives::default();
    for crawl in &page {
        let earlier = completed
            .iter()
            .find(|other| milliseconds(other.created_at) < milliseconds(crawl.created_at));
        let comparison = match earlier.filter(|_| is_completed(crawl)) {
            Some(before) => {
                archives.load(&txn, &[crawl.id, before.id]).await?;
                let (now, then) = (archives.0.get(&crawl.id), archives.0.get(&before.id));
                now.zip(then)
                    .map(|(now, then)| campaign_comparison(before, then, now))
            }
            None => None,
        };
        let counts = if let Some(archive) = archives.0.get(&crawl.id) {
            archive.counts()
        } else {
            let counted = PageCounts::of(&txn, &[crawl.id]).await?;
            counted.get(&crawl.id).copied().unwrap_or_default()
        };
        let summary = summary_of(crawl, counts);
        items.push(CampaignItem {
            run_id: crawl.id,
            created_at: summary.created_at,
            status: summary.status,
            inspected_pages: summary.inspected,
            finding_count: summary.findings,
            coverage: summary.coverage,
            comparison,
        });
    }
    let scope = scope.ok_or_else(Problem::internal)?;
    Ok(Json(AuditCampaign {
        anchor_run_id: anchor.id,
        scope,
        limit,
        offset,
        has_more,
        items,
    }))
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn times_keep_their_milliseconds() {
        assert_eq!(
            millis(datetime!(2025-02-02 00:00:00.1234 UTC)),
            "2025-02-02T00:00:00.123Z"
        );
        assert_eq!(page_state(Some("read")), "inspected");
        assert_eq!(page_state(Some("no_answer")), "unavailable");
        assert_eq!(page_state(Some("redirected")), "discovered");
        assert_eq!(page_state(None), "unobserved");
    }
}
