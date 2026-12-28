// SPDX-License-Identifier: Apache-2.0
//! The audit of a site as it stands: the start page, then the pages its sitemaps list, then what they link to.

use std::collections::{HashSet, VecDeque};

use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_page_reader::address::without_fragment;
use ever_pinler_page_reader::{Budget, Failure, PAGE, Reader, Site, sitemaps};
use ever_pinler_page_rule_api::{LeftOut, PageMethod, PageRuleBook, RulePage, TOO_MANY_FINDINGS};
use ever_pinler_research_provider_api::{Observation, Observed, Priority, Project, RunResult};
use serde_json::{Value, json};
use url::Url;

use crate::coverage::{self, Attempt, details};
use crate::evidence::{EVIDENCE_LIMIT, Evidence, append, milliseconds};
use crate::input::{Asked, Sitemaps};
use crate::page::{self, Links, Sheet, UNREADABLE, Way, said};
use crate::{AuditLimits, MOST_PAGES};

/// How many addresses an audit remembers. A link that would be one more is not followed.
const LONGEST_QUEUE: usize = 100;

/// The sentences about what an audit left out.
mod note {
    pub(super) const LONG_ADDRESS: &str = "A discovered URL exceeded the URL length limit.";
    pub(super) const MANY_LINKS: &str =
        "The link discovery queue limit left additional links unqueued.";
    pub(super) const MANY_PAGES: &str = "The page attempt limit left discovered URLs uninspected.";
    pub(super) const NOT_INSPECTED: &str =
        "One or more attempted pages could not be inspected as HTML.";
}

/// A live audit to do.
pub(crate) struct Live<'a> {
    pub call: &'a Call,
    pub rules: &'a PageRuleBook,
    pub reader: &'a Reader,
    pub limits: &'a AuditLimits,
    pub project: &'a Project,
    pub asked: &'a Asked,
    /// The most pages.
    pub pages: u8,
    pub sitemaps: Option<&'a Sitemaps>,
}

/// Why an audit goes no further.
enum Stop {
    /// It reached a limit. The pages it has are its result.
    Limit(&'static str),
    /// It has no result.
    Failed(CallError),
}

/// An audit without a result. The person may read why, because the audit holds no account and costs nothing.
pub(crate) fn not_audited(log: impl Into<String>, why: &str) -> CallError {
    let sentence = format!("The site could not be audited. {why}");
    CallError::permanent("page_not_read", log).person(sentence)
}

impl From<Failure> for Stop {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Limit(limit) => Self::Limit(limit),
            other => Self::Failed(not_audited(other.in_a_crawl(), &other.sentence())),
        }
    }
}

/// A page to go to.
struct Queued {
    url: Url,
    source: &'static str,
    from: String,
}

/// What was found at an address.
#[derive(Default)]
struct Seen {
    result: RunResult,
    /// The address of the page when it was judged as one.
    judged: Option<Url>,
    /// The plugins of page rules that failed on it.
    failed_rules: Vec<LeftOut>,
}

impl Seen {
    /// Findings about something that is no page to judge.
    fn only(sheet: Sheet) -> Self {
        Self {
            result: sheet.result,
            ..Self::default()
        }
    }
}

/// Notes why a page could not be looked at.
fn unavailable(mut sheet: Sheet, why: &str) -> Sheet {
    sheet.note("collection-error", "Collection unavailable", said(why));
    sheet
}

struct Walk<'a> {
    live: &'a Live<'a>,
    budget: &'a Budget<'a>,
    queue: VecDeque<Queued>,
    /// Every address that was queued or answered.
    known: HashSet<Url>,
    attempts: Vec<Attempt>,
    /// The addresses of the pages it judged.
    inspected: Vec<Url>,
    evidence: Evidence,
    /// The plugins of page rules that failed on a page, once for each page.
    failed_rules: Vec<LeftOut>,
    reasons: Vec<&'static str>,
    has_more_links: bool,
}

/// Audits a site. What it could not read is told in the result; only a start page nobody can read is an error. Beside
/// the result stand the plugins of page rules that failed on a page.
pub(crate) async fn audit(live: Live<'_>) -> Answer<(RunResult, Vec<LeftOut>)> {
    let start = &live.asked.start;
    let budget = Budget::new(live.reader, live.limits.of_the_reader());
    let mut site = Site::new(live.asked.domain.clone(), &budget);
    let named = match live.sitemaps {
        Some(Sitemaps::At(url)) => Some(url),
        _ => None,
    };
    let pages = usize::from(live.pages.min(MOST_PAGES));
    let limits = sitemaps::Limits::of_an_audit(pages);
    let found = match live.sitemaps {
        Some(_) => Some(sitemaps::discover(&mut site, start, named, limits).await),
        None => None,
    };

    let mut walk = Walk::new(&live, &budget);
    for page in found.iter().flat_map(|found| &found.pages) {
        walk.queue(page.url.clone(), "sitemap", page.list.to_string());
    }
    while walk.attempts.len() < pages {
        match walk.step(&mut site).await {
            Ok(true) => {}
            Ok(false) => break,
            Err(Stop::Limit(limit)) => {
                walk.reason(limit);
                break;
            }
            Err(Stop::Failed(error)) => return Err(error),
        }
    }

    let coverage = walk.coverage(pages);
    let mut result = walk.evidence.result;
    if let Some(found) = &found {
        let files = found.files.iter().map(coverage::of_a_sitemap);
        result.observations.extend(files);
        let search = coverage::of_the_search(start, named, &limits, found);
        result.observations.push(search);
    }
    result.observations.push(coverage);
    Ok((result, walk.failed_rules))
}

impl<'a> Walk<'a> {
    fn new(live: &'a Live<'a>, budget: &'a Budget<'a>) -> Self {
        let mut walk = Self {
            live,
            budget,
            queue: VecDeque::new(),
            known: HashSet::new(),
            attempts: Vec::new(),
            inspected: Vec::new(),
            evidence: Evidence::default(),
            failed_rules: Vec::new(),
            reasons: Vec::new(),
            has_more_links: false,
        };
        let start = &live.asked.start;
        walk.queue(start.clone(), "start", start.to_string());
        walk
    }

    fn reason(&mut self, sentence: &'static str) {
        if !self.reasons.contains(&sentence) {
            self.reasons.push(sentence);
        }
    }

    /// Queues an address it does not know yet.
    fn queue(&mut self, url: Url, source: &'static str, from: String) {
        if self.known.insert(url.clone()) {
            self.queue.push_back(Queued { url, source, from });
        }
    }

    /// Goes to the next page. False: there is none.
    async fn step(&mut self, site: &mut Site<'_>) -> Result<bool, Stop> {
        if self.queue.is_empty() {
            return Ok(false);
        }
        self.budget.check_time()?;
        let Some(next) = self.queue.pop_front() else {
            return Ok(false);
        };
        if self.inspected.contains(&next.url) {
            return Ok(true);
        }
        let place = self.attempts.len();
        self.attempts.push(Attempt {
            requested_url: next.url.to_string(),
            source: next.source,
            from: next.from,
            outcome: Attempt::UNAVAILABLE.to_owned(),
            final_url: None,
        });
        let visited = self.visit(site, next.url, place).await;
        if matches!(visited, Err(Stop::Limit(_))) {
            self.outcome(place, Attempt::LIMIT);
        }
        visited.map(|()| true)
    }

    fn outcome(&mut self, place: usize, outcome: impl Into<String>) {
        if let Some(attempt) = self.attempts.get_mut(place) {
            attempt.outcome = outcome.into();
        }
    }

    /// Reads a page and keeps its findings, all of them or none.
    async fn visit(&mut self, site: &mut Site<'_>, url: Url, place: usize) -> Result<(), Stop> {
        let seen = self.inspect(site, url, place).await?;
        self.budget.check_time()?;
        if !self.evidence.add(seen.result, self.live.limits) {
            return Err(self.budget.end(EVIDENCE_LIMIT).into());
        }
        self.inspected.extend(seen.judged);
        self.failed_rules.extend(seen.failed_rules);
        Ok(())
    }

    /// Whether the audit is about this page and no other, so there is no result without it.
    fn is_only_page(&self, place: usize) -> bool {
        place == 0 && self.live.sitemaps.is_none()
    }

    /// What an address shows.
    async fn inspect(&mut self, site: &mut Site<'_>, url: Url, place: usize) -> Result<Seen, Stop> {
        let answer = match site.read(&url, PAGE).await {
            Ok(answer) => answer,
            Err(failure) => {
                self.budget.check_time()?;
                if self.is_only_page(place) || matches!(failure, Failure::Limit(_)) {
                    return Err(failure.into());
                }
                let sheet = Sheet::new(&url, PageMethod::Http);
                return Ok(Seen::only(unavailable(sheet, &failure.in_a_crawl())));
            }
        };
        let url = without_fragment(answer.url.clone());
        if let Some(attempt) = self.attempts.get_mut(place) {
            attempt.final_url = Some(url.to_string());
        }
        if self.inspected.contains(&url) {
            self.outcome(place, Attempt::INSPECTED_BEFORE);
            return Ok(Seen::default());
        }
        self.known.insert(url.clone());
        let mut sheet = Sheet::new(&url, PageMethod::Http);
        let status = sheet.observe("HTTP status", Some(Observed::Number(answer.status.into())));
        if !answer.is_success() {
            self.outcome(place, format!("HTTP {}", answer.status));
            let reason = format!(
                "The page returned HTTP {}. Verify that intended visitors and crawlers can access it.",
                answer.status
            );
            sheet.advise(Priority::High, "Review the HTTP response", reason, status);
            return Ok(Seen::only(sheet));
        }
        if !answer.is_html() {
            self.outcome(place, Attempt::NOT_HTML);
            let kind = answer.header("content-type");
            let kind = kind.map(Observed::Text);
            sheet.observe("Non-HTML resource", kind);
            return Ok(Seen::only(sheet));
        }

        let html = answer.text();
        let robots = answer.header("x-robots-tag");
        let own = Sheet::new(&url, PageMethod::Http);
        let judged = page::judge(html.clone(), own, url.clone(), robots, self.way());
        let Some((own, links)) = self.budget.before_the_end(judged).await? else {
            if self.is_only_page(place) {
                return Err(Stop::Failed(not_audited(UNREADABLE, UNREADABLE)));
            }
            return Ok(Seen::only(unavailable(sheet, UNREADABLE)));
        };
        let failed_rules = self.ask_rules(html, &url, &mut sheet.result).await?;
        append(&mut sheet.result, own);
        self.follow(links, &url);
        self.outcome(place, Attempt::INSPECTED);
        Ok(Seen {
            result: sheet.result,
            judged: Some(url),
            failed_rules,
        })
    }

    /// Adds what the page rules find on a page. The answer names the plugins that failed. They get no more time than the
    /// audit has left.
    async fn ask_rules(
        &self,
        html: String,
        url: &Url,
        result: &mut RunResult,
    ) -> Result<Vec<LeftOut>, Stop> {
        let page = RulePage {
            url: url.to_string(),
            html,
            method: PageMethod::Http,
            project: self.live.project.clone(),
        };
        let rule = self.live.asked.rule.as_deref();
        let asked = self.live.rules.inspect(self.live.call, &page, rule, result);
        let answered = self.budget.before_the_end(asked).await?;
        answered.map_err(|_| self.budget.end(TOO_MANY_FINDINGS).into())
    }

    /// Where the links of the next page may lead.
    fn way(&self) -> Way {
        Way {
            site: self.live.asked.domain.clone(),
            known: self.known.clone(),
            room: LONGEST_QUEUE.saturating_sub(self.known.len()),
        }
    }

    fn follow(&mut self, links: Links, from: &Url) {
        if links.has_longer {
            self.reason(note::LONG_ADDRESS);
        }
        self.has_more_links |= links.has_more;
        for link in links.first {
            self.queue(link, "link", from.to_string());
        }
    }

    /// The last row of the result.
    fn coverage(&mut self, pages: usize) -> Observation {
        let is_left = |queued: &&Queued| !self.inspected.contains(&queued.url);
        let remaining = self.queue.iter().filter(is_left).count();
        if self.has_more_links {
            self.reason(note::MANY_LINKS);
        }
        if remaining > 0 && self.attempts.len() >= pages {
            self.reason(note::MANY_PAGES);
        }
        if !self.attempts.iter().all(Attempt::was_inspected) {
            self.reason(note::NOT_INSPECTED);
        }
        let used = self.budget.usage();
        let inspected: Value = self.inspected.iter().map(Url::as_str).collect();
        let told = details([
            ("pageLimit", pages.into()),
            ("inspectedUrls", inspected),
            ("attempts", json!(self.attempts)),
            ("remaining", remaining.into()),
            ("reasons", self.reasons.clone().into()),
            ("limits", self.live.limits.told().into()),
            (
                "usage",
                json!({
                    "requests": used.requests,
                    "transferBytes": used.bytes,
                    "evidenceBytes": self.evidence.bytes,
                    "elapsedMs": milliseconds(used.time),
                }),
            ),
        ]);
        coverage::of_the_pages(&self.live.asked.start, self.inspected.len(), told)
    }
}
