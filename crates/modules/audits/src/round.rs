// SPDX-License-Identifier: Apache-2.0
//! One round of a crawl: a few pages read and checked, then written with what is left to read, in one transaction.
//!
//! A round writes only when the crawl is still at the turn it began with, so a round that runs twice after a restart
//! writes once. The next round is queued in the same transaction, unless a person paused the crawl meanwhile.

use std::sync::Arc;
use std::time::{Duration, Instant};

use ever_pinler_audit_rule_api::{AuditRules, Issue, Page, PageCheck, RobotsFile, SitemapList};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Call;
use ever_pinler_core::name::JobKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_crawler::scope::Scope;
use ever_pinler_crawler::{Clock, Crawler, Frontier, Manners, Start};
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, NewJob};
use ever_pinler_module_api::ModuleContext;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::crawls::{self, Plan};
use crate::store;
use crate::tables::crawl::{self, State};
use crate::{CRAWLER_NAME, ROBOTS_NAME, finish};

const ROUND: JobKind = JobKind::from_static("crawl-round");
/// Pages one round reads. At one page a second a round takes less than a minute.
const PAGES_PER_ROUND: u32 = 40;
/// The time in which a round takes new addresses. A slow site reads fewer pages a round, so a round of one crawl
/// never holds a place for long while rounds of other crawls wait.
const ROUND_TIME: Duration = Duration::from_mins(5);
/// The longest a round may run: its time, and the pages begun by then read to their end with their retries.
const LONGEST_ROUND: Duration = Duration::from_mins(30);
/// Crawls of different workspaces that read at the same time on one server.
const PARALLEL_ROUNDS: usize = 4;

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(ROUND, Round)
        .limit(LONGEST_ROUND)
        .parallel(PARALLEL_ROUNDS)
}

/// Queues the round that follows `turn`. A second one for the same turn is not queued while the first one is there.
pub(crate) async fn queue(
    cx: &ModuleContext,
    txn: &TenantTxn,
    crawl: Uuid,
    turn: i32,
) -> Result<(), DbErr> {
    let job = NewJob::about(ROUND, crawl).key(format!("{crawl}:{turn}"));
    cx.jobs().add(txn, job).await?;
    Ok(())
}

/// The rules for crawlers and the sitemaps, as the crawl found them when it began.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct SiteFacts {
    pub(crate) robots: Option<RobotsFile>,
    pub(crate) sitemaps: Vec<SitemapList>,
    pub(crate) sitemaps_complete: bool,
}

struct Round;

#[async_trait]
impl JobHandler<ModuleContext> for Round {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let txn = cx.txn(&scope).await?;
        let found = crawls::find(&txn, id).await?;
        txn.rollback().await?;
        let Some(crawl) = found else {
            return Ok(());
        };
        let left = crawl
            .frontier
            .clone()
            .map(serde_json::from_value::<Frontier>);
        let left = left.transpose().map_err(permanent)?;
        match crawl.state {
            State::Running if left.as_ref().is_some_and(Frontier::is_over) => {
                finish::finish(cx, &scope, &crawl, State::Done).await
            }
            State::Running => read(cx, &scope, &crawl, left).await,
            State::Stopping => finish::finish(cx, &scope, &crawl, State::Stopped).await,
            State::Paused | State::Done | State::Stopped | State::Failed => Ok(()),
        }
    }

    async fn ended(&self, cx: &ModuleContext, job: &Job, end: &JobEnd) -> Result<(), JobError> {
        // The log of a failure stays with the job, for the people who run the server: the reason a person reads
        // names no part of the server.
        let why = match end {
            JobEnd::Failed { .. } => "The crawl could not go on because of an error on the server.",
            JobEnd::PastLimit => "The crawl took too long and was given up.",
            JobEnd::Cancelled => "The module was off for too long.",
        };
        let txn = cx.txn(&job.scope()?).await?;
        crawls::fail(&txn, job.record()?, why, cx.now()).await?;
        txn.commit().await?;
        Ok(())
    }
}

/// Reads the next pages and writes them. The first round of a crawl reads the rules for crawlers and the sitemaps
/// alone, so no round has to read both the sitemaps and pages in its time.
async fn read(
    cx: &ModuleContext,
    scope: &TenantScope,
    crawl: &crawl::Model,
    left: Option<Frontier>,
) -> Result<(), JobError> {
    let plan: Plan = serde_json::from_value(crawl.plan.clone()).map_err(permanent)?;
    let crawler = crawler_for(cx, scope, &plan);
    let Some(mut frontier) = left else {
        let begun = crawler.begin(&start_of(&plan)).await;
        let facts = SiteFacts {
            robots: begun.robots,
            sitemaps: begun.sitemaps.lists,
            sitemaps_complete: begun.sitemaps.is_complete,
        };
        let round = Written {
            frontier: &begun.frontier,
            began: Some(&facts),
            pages: &[],
            issues: &[],
        };
        return write(cx, scope, crawl, round).await;
    };
    let pages = crawler
        .walk(&mut frontier, PAGES_PER_ROUND, ROUND_TIME)
        .await;
    let issues = check_pages(cx, scope, &pages).await?;
    let round = Written {
        frontier: &frontier,
        began: None,
        pages: &pages,
        issues: &issues,
    };
    write(cx, scope, crawl, round).await
}

/// What one round writes.
struct Written<'a> {
    frontier: &'a Frontier,
    began: Option<&'a SiteFacts>,
    pages: &'a [Page],
    issues: &'a [Issue],
}

/// Writes a round and queues the next one, unless another round wrote first.
async fn write(
    cx: &ModuleContext,
    scope: &TenantScope,
    crawl: &crawl::Model,
    round: Written<'_>,
) -> Result<(), JobError> {
    let txn = cx.txn(scope).await?;
    let Some(now) = crawls::take_turn(&txn, crawl).await? else {
        txn.rollback().await?;
        return Ok(());
    };
    store::add_pages(&txn, crawl, round.pages).await?;
    store::add_issues(&txn, crawl.id, round.issues).await?;
    let read = i32::try_from(round.pages.len()).unwrap_or(i32::MAX);
    crawls::advance(&txn, crawl, round.frontier, round.began, read).await?;
    if now.state != State::Paused {
        queue(cx, &txn, crawl.id, crawl.turn + 1).await?;
    }
    txn.commit().await?;
    Ok(())
}

/// The issues every set of rules that is on finds on the pages.
async fn check_pages(
    cx: &ModuleContext,
    scope: &TenantScope,
    pages: &[Page],
) -> Result<Vec<Issue>, JobError> {
    let (call, rules) = rules_of(cx, scope).await?;
    let mut issues = Vec::new();
    for page in pages {
        for rule in &rules {
            let check = PageCheck { page: page.clone() };
            let found = rule.check_page(&call, check).await?;
            issues.extend(found.issues);
        }
    }
    Ok(issues)
}

/// The call of the workspace, and the rules that are on for it.
pub(crate) async fn rules_of(
    cx: &ModuleContext,
    scope: &TenantScope,
) -> Result<(Call, Vec<Arc<dyn AuditRules>>), JobError> {
    let workspace = cx.workspaces().get(scope.workspace()).await?;
    let workspace = workspace.ok_or_else(|| JobError::Permanent("no such workspace".to_owned()))?;
    let found = cx.contributions::<dyn AuditRules>(scope).await;
    let found = found.map_err(|why| JobError::retry(format!("no rules: {why:?}")))?;
    let rules = found
        .working
        .into_iter()
        .map(|rule| rule.contract)
        .collect();
    Ok((cx.call(&workspace), rules))
}

fn start_of(plan: &Plan) -> Start {
    Start {
        addresses: vec![plan.start.clone()],
        sitemaps: Vec::new(),
        reads_sitemaps: plan.reads_sitemaps,
        limits: plan.limits(),
        sitemaps_for_at_most: ROUND_TIME,
    }
}

fn crawler_for(cx: &ModuleContext, workspace: &TenantScope, plan: &Plan) -> Crawler {
    let host = plan.start.host_str().unwrap_or_default();
    let scope = Scope::of_host(host)
        .with_names_below(plan.with_names_below)
        .including(&plan.include)
        .excluding(&plan.exclude);
    let outbound = Arc::new(cx.outbound_for(workspace));
    let manners = Manners::named(CRAWLER_NAME, ROBOTS_NAME);
    let clock = Arc::new(Waits(Instant::now()));
    Crawler::new(outbound, clock, scope, manners, plan.speed())
}

/// Real time, for a crawl that runs.
struct Waits(Instant);

#[async_trait]
impl Clock for Waits {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }

    async fn sleep(&self, how_long: Duration) {
        tokio::time::sleep(how_long).await;
    }
}

pub(crate) fn permanent(error: impl std::fmt::Display) -> JobError {
    JobError::Permanent(error.to_string())
}
