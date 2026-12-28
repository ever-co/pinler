// SPDX-License-Identifier: Apache-2.0
//! Reads the pages the answers of a workspace cite, at most so many a day, the most cited first. A reading counts for
//! 30 days; a page that is still cited then is read again.
//!
//! The crawler of the house reads them, so its manners hold here too: every host is asked for its rules before the first
//! of its pages, also one a redirect leads to, and between two requests stands the pause the site asks for. Each page is
//! kept as soon as it is read, so one that is slow or cannot be kept takes nothing from the others.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ever_pinler_core::async_trait;
use ever_pinler_core::name::JobKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_crawler::pace::LONGEST_PAUSE;
use ever_pinler_crawler::scope::Scope;
use ever_pinler_crawler::{Clock, Crawler, Manners, Speed};
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_host_rules::bare_host;
use ever_pinler_jobs::{Job, JobDecl, JobError, JobHandler, NewJob};
use ever_pinler_module_api::ModuleContext;
use futures_util::future::join_all;
use time::{OffsetDateTime, Time};
use url::Url;

use crate::domain::caps::next_day;
use crate::domain::cited_page::{Reading, page_text};
use crate::settings::pages_a_day;
use crate::store::pages::{
    DuePage, due, forget_uncited, is_answered_from, is_cited, keep, read_from,
};

/// The kind of the job.
pub(crate) const READ_PAGES: JobKind = JobKind::from_static("read-cited-pages");
/// The longest a turn may run: the time in which it begins pages, and the last of them read to its end.
const LONGEST: Duration = Duration::from_mins(5);
/// No page is begun after this long. The others wait for the next turn.
const BEGIN_FOR: Duration = Duration::from_mins(2);
/// The longest one page may take, with its redirects and with what its site makes it wait.
const LONGEST_VISIT: Duration = Duration::from_secs(150);
/// The workspaces whose pages are read at the same time on one server.
const PARALLEL: usize = 4;
/// The pages of one turn, and those of one site among them. The sites of a turn are read beside each other.
const BATCH: usize = 20;
const OF_ONE_SITE: usize = 5;
/// The most pages a turn chooses from.
const MOST_DUE: u64 = 1_000;
/// How long a reading counts, in days.
const KEPT: i64 = 30;
/// How Pinler names itself in a request, and the name robots files know it by.
const AGENT: &str = "EverPinler/0.1";
const ROBOTS_NAME: &str = "EverPinler";
const MOST_REDIRECTS: u8 = 3;
const PAGE_TIMEOUT_MS: u32 = 10_000;
const LARGEST_PAGE: u64 = 2_000_000;
const TOMORROW: &str = "the next day";
const MORE: &str = "the next cited pages";

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    let reading = ReadCitedPages::by(Arc::new(RealTime(Instant::now())));
    JobDecl::new(READ_PAGES, reading)
        .limit(LONGEST)
        .parallel(PARALLEL)
}

/// Reads the cited pages of the workspace from now on, inside the transaction that counted its answers.
pub(crate) async fn read_pages(cx: &ModuleContext, txn: &TenantTxn) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let job = NewJob::about(READ_PAGES, workspace).key(workspace.to_string());
    cx.jobs().add(txn, job).await?;
    Ok(())
}

/// The turns of one workspace.
pub(crate) struct ReadCitedPages {
    clock: Arc<dyn Clock>,
}

impl ReadCitedPages {
    /// Reads at the pace of this clock.
    pub(crate) fn by(clock: Arc<dyn Clock>) -> Self {
        Self { clock }
    }
}

#[async_trait]
impl JobHandler<ModuleContext> for ReadCitedPages {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let scope = job.scope()?;
        let now = cx.now();
        let since = now.saturating_sub(time::Duration::days(KEPT));
        let txn = cx.txn(&scope).await?;
        let read = read_from(&txn, now.replace_time(Time::MIDNIGHT)).await?;
        if read == 0 {
            forget_uncited(&txn, None).await?;
        }
        let left = pages_a_day(cx.env()).saturating_sub(read);
        let pages = due(&txn, since, left.min(MOST_DUE)).await?;
        let is_over = pages.is_empty() && !is_answered_from(&txn, since).await?;
        txn.commit().await?;
        if is_over {
            return Ok(());
        }
        if pages.is_empty() {
            let wait = (next_day(now) - now).unsigned_abs();
            return Err(JobError::not_now(TOMORROW, wait));
        }
        let turn = Turn {
            cx,
            scope: &scope,
            clock: &self.clock,
            ends: self.clock.now().saturating_add(BEGIN_FOR),
        };
        let sites = sites_of(pages).into_iter();
        join_all(sites.map(|(host, pages)| turn.read_site(host, pages))).await;
        // The longest pause a site can ask for, so it holds between two turns as well.
        Err(JobError::not_now(MORE, LONGEST_PAUSE))
    }
}

/// The pages of a turn by the host of their site. The first page of every site comes before the second of any, so sites
/// that are slow to answer leave room for the others. A page without a site stands under no name.
fn sites_of(due: Vec<DuePage>) -> BTreeMap<String, Vec<DuePage>> {
    let mut found: HashMap<String, usize> = HashMap::new();
    let mut ranked = Vec::new();
    for page in due {
        let address = Url::parse(&page.url).ok();
        let host = address.as_ref().and_then(Url::host_str).map(bare_host);
        let host = host.unwrap_or_default();
        let rank = found.entry(host.clone()).or_insert(0);
        *rank += 1;
        if *rank <= OF_ONE_SITE {
            ranked.push((*rank, host, page));
        }
    }
    ranked.sort_by_key(|(rank, _, _)| *rank);
    let mut sites: BTreeMap<String, Vec<DuePage>> = BTreeMap::new();
    for (_, host, page) in ranked.into_iter().take(BATCH) {
        sites.entry(host).or_default().push(page);
    }
    sites
}

/// One turn of one workspace.
struct Turn<'a> {
    cx: &'a ModuleContext,
    scope: &'a TenantScope,
    clock: &'a Arc<dyn Clock>,
    /// When no other page is begun, by the clock.
    ends: Duration,
}

impl Turn<'_> {
    /// Reads pages of one site, one after the other, and keeps each before it asks for the next.
    async fn read_site(&self, host: String, pages: Vec<DuePage>) {
        let crawler = self.crawler_for(&host);
        for page in pages {
            if self.clock.now() >= self.ends {
                return;
            }
            let read = read_page(&crawler, &page.url, self.cx.now());
            let read = tokio::time::timeout(LONGEST_VISIT, read).await;
            self.keep(&page, read.unwrap_or(Reading::Failed)).await;
        }
    }

    fn crawler_for(&self, host: &str) -> Crawler {
        let manners = Manners {
            timeout_ms: PAGE_TIMEOUT_MS,
            most_bytes: LARGEST_PAGE,
            most_redirects: MOST_REDIRECTS,
            ..Manners::named(AGENT, ROBOTS_NAME)
        };
        let site = Scope::of_host(host).with_names_below(true);
        let outbound = Arc::new(self.cx.outbound_for(self.scope));
        Crawler::new(outbound, self.clock.clone(), site, manners, Speed::GENTLE)
    }

    /// Keeps how the reading of a page ended. A page that cannot be kept is noted as one that could not be read, so it
    /// counts for the day and is not asked for again at once.
    async fn keep(&self, page: &DuePage, reading: Reading) {
        let Err(error) = self.write(page, reading).await else {
            return;
        };
        tracing::warn!(page = %page.page_key, %error, "a cited page could not be kept");
        if let Err(error) = self.write(page, Reading::Failed).await {
            tracing::warn!(page = %page.page_key, %error, "nor that it could not");
        }
    }

    /// A page whose last answer left while it was read is not kept.
    async fn write(&self, page: &DuePage, reading: Reading) -> Result<(), DbErr> {
        let txn = self.cx.txn(self.scope).await?;
        if !is_cited(&txn, page).await? {
            return Ok(());
        }
        keep(&txn, self.cx.ids(), page, reading, self.cx.now()).await?;
        txn.commit().await
    }
}

/// One page, through redirects on its own site.
async fn read_page(crawler: &Crawler, address: &str, now: OffsetDateTime) -> Reading {
    let Ok(address) = Url::parse(address) else {
        return Reading::Failed;
    };
    let (page, source) = crawler.source(address).await;
    if let Some(source) = source {
        return Reading::Read(page_text(&source, page.address.as_str(), now));
    }
    match page.answer.map(|answer| answer.status) {
        Some(404 | 410) => Reading::Gone,
        _ => Reading::Failed,
    }
}

/// Real time, for a reading that runs.
struct RealTime(Instant);

#[async_trait]
impl Clock for RealTime {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }

    async fn sleep(&self, how_long: Duration) {
        tokio::time::sleep(how_long).await;
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    #[test]
    fn a_site_with_many_pages_leaves_room_for_the_others() {
        let page = |host: &str, number: usize| DuePage {
            project_id: Uuid::nil(),
            page_key: format!("{host}/{number}"),
            url: format!("https://{host}/{number}"),
        };
        let forum = (0..30).map(|number| page("forum.example.com", number));
        let bare = (30..60).map(|number| page("www.forum.example.com", number));
        let others = (0..30).map(|number| page(&format!("site{number:02}.example.com"), number));
        let sites = sites_of(forum.chain(bare).chain(others).collect());
        let chosen: usize = sites.values().map(Vec::len).sum();
        assert_eq!(chosen, BATCH);
        assert_eq!(sites.len(), BATCH, "one page of each site comes first");
        let first = &sites["forum.example.com"];
        assert_eq!(first[0].page_key, "forum.example.com/0", "the most cited");

        let forum = (0..30).map(|number| page("forum.example.com", number));
        let sites = sites_of(forum.collect());
        assert_eq!(sites["forum.example.com"].len(), OF_ONE_SITE);
    }
}
