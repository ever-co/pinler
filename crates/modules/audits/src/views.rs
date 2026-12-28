// SPDX-License-Identifier: Apache-2.0
//! What the operations take and answer.

use ever_pinler_audit_rule_api::Rule;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use url::Url;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::crawls::{Plan, state_name};
use crate::tables::{crawl, issue, page};

/// How to crawl a site. Every field may be left out.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CrawlInput {
    /// The first address. Without it: the home page of the project's domain.
    #[schema(value_type = Option<String>, format = Uri)]
    pub(crate) start: Option<Url>,
    /// The most pages to read: 500 when left out.
    pub(crate) most_pages: Option<u32>,
    /// The most links from the start: 20 when left out.
    pub(crate) deepest: Option<u16>,
    /// Requests to one host at once: 2 when left out.
    pub(crate) parallel: Option<u8>,
    /// The pause between two requests to one host in milliseconds: 500 when left out.
    pub(crate) pause_ms: Option<u32>,
    /// Only addresses that fit one of these patterns, `*` for any text and `$` for the end.
    pub(crate) include: Option<Vec<String>>,
    /// No address that fits one of these patterns.
    pub(crate) exclude: Option<Vec<String>>,
    /// Whether the pages the sitemaps name are read too: yes when left out.
    pub(crate) reads_sitemaps: Option<bool>,
    /// Whether the other names below the domain, such as its blog, belong to the site: no when left out.
    pub(crate) with_names_below: Option<bool>,
}

/// One crawl.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CrawlView {
    pub(crate) id: Uuid,
    pub(crate) project_id: Option<Uuid>,
    pub(crate) start: String,
    /// `running`, `paused`, `stopping`, `done`, `stopped` or `failed`.
    pub(crate) state: &'static str,
    pub(crate) plan: Plan,
    /// Addresses read so far.
    pub(crate) pages: i32,
    pub(crate) errors: i32,
    pub(crate) warnings: i32,
    pub(crate) notices: i32,
    /// From 0 to 100, once the crawl is over.
    pub(crate) health: Option<i32>,
    /// Why it failed.
    pub(crate) message: Option<String>,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment::option")]
    pub(crate) ended_at: Option<OffsetDateTime>,
}

impl CrawlView {
    pub(crate) fn of(row: crawl::Model) -> Option<Self> {
        let plan = serde_json::from_value(row.plan).ok()?;
        Some(Self {
            id: row.id,
            project_id: row.project_id,
            start: row.start,
            state: state_name(row.state),
            plan,
            pages: row.pages,
            errors: row.errors,
            warnings: row.warnings,
            notices: row.notices,
            health: row.health,
            message: row.message,
            created_at: row.created_at,
            ended_at: row.ended_at,
        })
    }
}

/// One address a crawl read.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PageRow {
    /// Its place in the crawl.
    pub(crate) place: i32,
    pub(crate) asked: String,
    pub(crate) address: String,
    pub(crate) status: Option<i32>,
    /// `read`, `not_html`, `refused`, `leads_away`, `redirect_loop`, `too_many_redirects`, `redirected`,
    /// `broken_redirect`, `robots_refused` or `no_answer`.
    pub(crate) outcome: String,
    pub(crate) depth: Option<i32>,
    pub(crate) title: Option<String>,
    pub(crate) words: i32,
    pub(crate) first_byte_ms: Option<i32>,
    pub(crate) bytes: Option<i64>,
    pub(crate) links_out: i32,
    pub(crate) links_in: i32,
}

impl From<page::Model> for PageRow {
    fn from(row: page::Model) -> Self {
        Self {
            place: row.place,
            asked: row.asked,
            address: row.address,
            status: row.status,
            outcome: row.outcome,
            depth: row.depth,
            title: row.title,
            words: row.words,
            first_byte_ms: row.first_byte_ms,
            bytes: row.bytes,
            links_out: row.links_out,
            links_in: row.links_in,
        }
    }
}

/// How the pages table is sorted.
#[derive(Debug, Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PageOrder {
    /// In the order they were read.
    #[default]
    Place,
    /// The slowest first.
    Slowest,
    /// The fewest words first.
    FewestWords,
    /// The fewest links in first.
    FewestLinksIn,
    /// The deepest first.
    Deepest,
}

/// Filters of the pages table.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub(crate) struct PageFilter {
    /// A piece of the address or the title.
    pub(crate) search: Option<String>,
    /// Only pages with this outcome.
    pub(crate) outcome: Option<String>,
    /// Only pages with this status.
    pub(crate) status: Option<i32>,
    #[param(inline)]
    pub(crate) order: Option<PageOrder>,
}

/// Filters of the link ideas: the ideas of one page.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct IdeaFilter {
    /// Only the ideas of the page at this address that could link.
    pub(crate) from: Option<String>,
    /// Only the ideas of the page at this address that could be linked to.
    pub(crate) to: Option<String>,
}

/// A page of the pages table.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PageList {
    /// Pages that fit the filters.
    pub(crate) total: u64,
    pub(crate) items: Vec<PageRow>,
}

/// A link of one page.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LinkRow {
    /// The other end: where the link goes, or the page it comes from.
    pub(crate) address: String,
    pub(crate) anchor: String,
    /// `body`, `navigation`, `header`, `footer` or `aside`.
    pub(crate) place: String,
    pub(crate) nofollow: bool,
    pub(crate) inside: bool,
}

/// One page with its links and its issues.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PageDetail {
    pub(crate) page: PageRow,
    pub(crate) links_out: Vec<LinkRow>,
    pub(crate) links_in: Vec<LinkRow>,
    pub(crate) issues: Vec<IssueRow>,
}

/// One issue with what its rule says.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IssueRow {
    /// Rule, page and part: the same in every crawl.
    pub(crate) key: String,
    pub(crate) rule: String,
    pub(crate) group: Option<String>,
    pub(crate) title: Option<String>,
    /// `error`, `warning` or `notice`.
    pub(crate) severity: String,
    pub(crate) address: String,
    pub(crate) part: Option<String>,
    pub(crate) evidence: String,
    pub(crate) related: Vec<String>,
    /// `new`, `open` or `fixed`, against the crawl before.
    pub(crate) change: String,
}

impl IssueRow {
    pub(crate) fn of(row: issue::Model, rule: Option<&Rule>) -> Self {
        let related = serde_json::from_value(row.related).unwrap_or_default();
        Self {
            key: row.key,
            rule: row.rule,
            group: rule.map(|rule| crate::store::name_of(&rule.group)),
            title: rule.map(|rule| rule.title.clone()),
            severity: row.severity,
            address: row.address,
            part: row.part,
            evidence: row.evidence,
            related,
            change: crate::store::name_of(&row.change),
        }
    }
}

/// Filters of the issues.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub(crate) struct IssueFilter {
    /// Only issues of this rule.
    pub(crate) rule: Option<String>,
    /// Only issues of the rules of this group.
    pub(crate) group: Option<String>,
    /// Only issues of this severity.
    pub(crate) severity: Option<String>,
    /// Only `new`, `open` or `fixed` issues. Without it: new and open.
    pub(crate) change: Option<String>,
    /// Only issues of this page.
    pub(crate) address: Option<String>,
}

/// A page of the issues.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IssueList {
    pub(crate) total: u64,
    pub(crate) items: Vec<IssueRow>,
}

/// The issue to fix.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct IssueKey {
    /// The key of the issue.
    pub(crate) key: String,
}

/// How to fix one issue, for a person and for an agent.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IssueFix {
    pub(crate) issue: IssueRow,
    /// Why it matters.
    pub(crate) why: String,
    /// How to fix it.
    pub(crate) fix: String,
    /// A task to give an agent that can change the site: the page, what was found, what to do and what to expect.
    pub(crate) prompt: String,
}

/// One point of the trend.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HealthPoint {
    pub(crate) crawl: Uuid,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) at: OffsetDateTime,
    pub(crate) health: Option<i32>,
    pub(crate) pages: i32,
    pub(crate) errors: i32,
    pub(crate) warnings: i32,
    pub(crate) notices: i32,
}

/// The issues of one group in the last crawl.
#[derive(Debug, Clone, Default, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GroupCount {
    pub(crate) group: String,
    pub(crate) errors: u32,
    pub(crate) warnings: u32,
    pub(crate) notices: u32,
}

/// The health of a project's site.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiteHealth {
    /// How the health is counted.
    pub(crate) formula: &'static str,
    /// The last crawl that ended, and the one that runs, if any.
    pub(crate) last: Option<CrawlView>,
    pub(crate) running: Option<CrawlView>,
    /// The crawls that ended, the oldest first, at most the last 30.
    pub(crate) trend: Vec<HealthPoint>,
    /// The issues of the last crawl by group.
    pub(crate) groups: Vec<GroupCount>,
}

/// One rule of the site audit.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RuleView {
    /// Its id, the same in every crawl.
    pub(crate) id: String,
    /// `answers`, `redirects`, `indexing`, `titles`, `descriptions`, `headings`, `content`, `links`, `images`,
    /// `languages`, `sitemaps`, `data`, `speed` or `experience`.
    pub(crate) group: String,
    /// `error`, `warning` or `notice`.
    pub(crate) severity: String,
    /// `page` when it looks at one page, `site` when it compares pages.
    pub(crate) reach: String,
    pub(crate) title: String,
    /// Why it matters.
    pub(crate) why: String,
    /// How to fix it.
    pub(crate) fix: String,
}

impl From<Rule> for RuleView {
    fn from(rule: Rule) -> Self {
        Self {
            group: crate::store::name_of(&rule.group),
            severity: rule.severity.name().to_owned(),
            reach: crate::store::name_of(&rule.reach),
            id: rule.id,
            title: rule.title,
            why: rule.why,
            fix: rule.fix,
        }
    }
}
