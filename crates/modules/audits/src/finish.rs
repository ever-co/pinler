// SPDX-License-Identifier: Apache-2.0
//! The end of a crawl: the rules that compare pages, the comparison with the crawl before, the health, the event.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ever_pinler_audit_rule_api::{
    AuditRules, Reach, RuleBook, Severity, SiteBuilder, SiteCheck, SitePage,
};
use ever_pinler_audits_api::{CrawlEnd, CrawlEnded};
use ever_pinler_core::contract::{Call, Nothing};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::JobError;
use ever_pinler_module_api::ModuleContext;
use url::Url;

use crate::compare::compare;
use crate::crawls::{self, Ending, Plan};
use crate::health::Worst;
use crate::ideas::link_ideas;
use crate::round::{self, SiteFacts};
use crate::store;
use crate::tables::crawl::{self, State};
use crate::tables::issue::{self, Change};

/// The outcome of a page whose HTML was read.
pub(crate) const READ: &str = "read";

/// The check of the whole site, made from what the crawl wrote.
pub(crate) async fn site_of(
    txn: &TenantTxn,
    crawl: &crawl::Model,
    is_complete: bool,
) -> Result<SiteCheck, DbErr> {
    let facts = crawl.site.clone().map(serde_json::from_value::<SiteFacts>);
    let facts = facts
        .transpose()
        .map_err(|error| DbErr::Custom(error.to_string()))?;
    let facts = facts.unwrap_or_default();
    let plan = serde_json::from_value::<Plan>(crawl.plan.clone());
    let reads_sitemaps = plan.is_ok_and(|plan| plan.reads_sitemaps);
    let mut builder = SiteBuilder::new(facts.robots, facts.sitemaps, reads_sitemaps, is_complete);
    for row in store::pages(txn, crawl.id).await? {
        let line = serde_json::from_value::<SitePage>(row.line);
        builder.page(line.map_err(|error| DbErr::Custom(error.to_string()))?);
    }
    for (from, to) in store::inside_links(txn, crawl.id).await? {
        if let (Ok(from), Ok(to)) = (u32::try_from(from), Url::parse(&to)) {
            builder.link(from, &to);
        }
    }
    Ok(builder.finish())
}

/// Ends a crawl: finds the issues of the site, compares them, counts them and says so.
pub(crate) async fn finish(
    cx: &ModuleContext,
    scope: &TenantScope,
    crawl: &crawl::Model,
    end: State,
) -> Result<(), JobError> {
    let is_complete = end == State::Done && !crawl.is_cut;
    let ended = crawl::Model {
        state: end,
        ..crawl.clone()
    };
    let txn = cx.txn(scope).await?;
    let site = site_of(&txn, crawl, is_complete).await?;
    let before = crawls::before(&txn, crawl).await?;
    let before_issues = match &before {
        Some(before) => store::issues(&txn, before.id).await?,
        None => Vec::new(),
    };
    txn.rollback().await?;
    let (call, rules) = round::rules_of(cx, scope).await?;
    let mut found = Vec::new();
    for rule in &rules {
        found.extend(rule.check_site(&call, site.clone()).await?.issues);
    }
    let reaches = reaches(&call, &rules).await?;
    let looked_again = LookedAgain {
        read: site
            .pages
            .iter()
            .flat_map(|page| [page.asked.to_string(), page.address.to_string()])
            .collect(),
        reaches,
        both_complete: before
            .as_ref()
            .is_some_and(|before| crawls::is_complete(before) && crawls::is_complete(&ended)),
    };
    let txn = cx.txn(scope).await?;
    if crawls::take_turn(&txn, crawl).await?.is_none() {
        txn.rollback().await?;
        return Ok(());
    }
    store::add_issues(&txn, crawl.id, &found).await?;
    store::set_links_in(&txn, crawl.id, &site).await?;
    store::add_ideas(&txn, crawl.id, &link_ideas(&site)).await?;
    store::let_old_links_go(&txn, crawl).await?;
    let open: HashSet<String> = before_issues
        .iter()
        .filter(|issue| issue.change != Change::Fixed)
        .map(|issue| issue.key.clone())
        .collect();
    let keys = store::open_keys(&txn, crawl.id).await?;
    let (changes, fixed) = compare(keys.iter().map(String::as_str), &open);
    let still: Vec<String> = changes
        .into_iter()
        .filter(|(_, change)| *change == Change::Open)
        .map(|(key, _)| key.to_owned())
        .collect();
    store::mark_open(&txn, crawl.id, &still).await?;
    let fixed: HashSet<String> = fixed.into_iter().collect();
    let gone: Vec<_> = before_issues
        .into_iter()
        .filter(|issue| fixed.contains(&issue.key) && looked_again.covers(issue))
        .collect();
    let fixed = gone.len();
    store::add_fixed(&txn, crawl.id, gone).await?;
    let ending = count(&txn, crawl, &site).await?;
    crawls::end(&txn, crawl, end, ending, cx.now()).await?;
    let event = CrawlEnded {
        crawl: crawl.id,
        project: crawl.project_id,
        end: if end == State::Done {
            CrawlEnd::Done
        } else {
            CrawlEnd::Stopped
        },
        pages: u32::try_from(crawl.pages).unwrap_or_default(),
        health: ending.health.and_then(|health| u8::try_from(health).ok()),
        errors: u32::try_from(ending.errors).unwrap_or_default(),
        warnings: u32::try_from(ending.warnings).unwrap_or_default(),
        notices: u32::try_from(ending.notices).unwrap_or_default(),
        new: u32::try_from(keys.len().saturating_sub(still.len())).unwrap_or(u32::MAX),
        fixed: u32::try_from(fixed).unwrap_or(u32::MAX),
    };
    cx.events().emit(&txn, &event).await?;
    txn.commit().await?;
    Ok(())
}

/// Where a crawl looked again at what the crawl before found. An issue it no longer finds is fixed only there.
struct LookedAgain {
    /// The addresses it read, asked and answered.
    read: HashSet<String>,
    /// The reach of every rule that is on, by id.
    reaches: HashMap<String, Reach>,
    /// Whether this crawl and the one before read every page they found.
    both_complete: bool,
}

impl LookedAgain {
    /// Whether the crawl looked again where the issue was: the page of a page rule, every page for a rule of the
    /// whole site. A rule that is off looked nowhere.
    fn covers(&self, issue: &issue::Model) -> bool {
        match self.reaches.get(&issue.rule) {
            Some(Reach::Page) => self.read.contains(&issue.address),
            Some(Reach::Site) => self.both_complete,
            None => false,
        }
    }
}

/// The reach of every rule of the sets of rules that are on.
async fn reaches(
    call: &Call,
    rules: &[Arc<dyn AuditRules>],
) -> Result<HashMap<String, Reach>, JobError> {
    let mut reaches = HashMap::new();
    for set in rules {
        let RuleBook { rules } = set.describe(call, Nothing {}).await?;
        for rule in rules {
            reaches.entry(rule.id).or_insert(rule.reach);
        }
    }
    Ok(reaches)
}

/// The issues by severity and the health, from what is written.
async fn count(txn: &TenantTxn, crawl: &crawl::Model, site: &SiteCheck) -> Result<Ending, DbErr> {
    let mut ending = Ending::default();
    let mut worst = Worst::default();
    for issue in store::issues(txn, crawl.id).await? {
        if issue.change == Change::Fixed {
            continue;
        }
        let severity = match issue.severity.as_str() {
            "error" => Severity::Error,
            "warning" => Severity::Warning,
            _ => Severity::Notice,
        };
        match severity {
            Severity::Error => ending.errors += 1,
            Severity::Warning => ending.warnings += 1,
            Severity::Notice => ending.notices += 1,
        }
        worst.add(&issue.address, severity);
    }
    let html = site
        .pages
        .iter()
        .filter(|page| store::name_of(&page.outcome) == READ);
    ending.health = worst.health(html.map(|page| page.address.as_str()));
    Ok(ending)
}
