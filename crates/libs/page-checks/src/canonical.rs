// SPDX-License-Identifier: Apache-2.0
//! Which address a page names as its own, and whether search engines can follow it there.

use std::collections::HashSet;
use std::sync::LazyLock;

use ever_pinler_page_reader::address::{is_on, site_of};
use ever_pinler_page_reader::html::{Tree, attribute, resolved};
use ever_pinler_page_reader::text::cut;
use ever_pinler_page_reader::{Budget, Failure};
use ever_pinler_text_rules::characters::{is_space, trim};
use regex::Regex;
use scraper::ElementRef;
use serde::Serialize;
use url::Url;

use crate::page::Page;
use crate::{Checks, Finding, Refused, limits};

/// How many pages a canonical is followed through.
const HOPS: usize = 5;
/// How many canonicals of one page are looked at. A page needs one.
const DECLARATIONS: usize = 100;
/// How much of an address stands in a finding, in units of UTF-16.
const SHOWN: usize = 200;

#[expect(clippy::expect_used, reason = "patterns written in the code")]
static IN_HEADER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<([^>]*)>\s*;([^,]*)").expect("a pattern"));
#[expect(clippy::expect_used, reason = "patterns written in the code")]
static IS_CANONICAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?-u:\b)rel\s*=\s*"?[^"]*(?-u:\b)canonical(?-u:\b)"#).expect("a pattern")
});

/// Where a canonical stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DeclaredIn {
    /// In a tag of the page.
    Html,
    /// In the header `Link` of the answer.
    Header,
}

/// A canonical as a page declares it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Declaration {
    /// Where it stands.
    pub source: DeclaredIn,
    /// The address as it is written.
    pub href: String,
    /// The full address. None: it is no address of the web.
    pub resolved: Option<String>,
    /// Whether it stands in the head, where it counts.
    pub in_head: bool,
}

/// A page on the way a canonical leads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hop {
    /// The address the page before names.
    pub url: String,
    /// The address that answered.
    pub final_url: Option<String>,
    /// Its status.
    pub status: Option<u16>,
    /// The canonical this page names.
    pub canonical: Option<String>,
    /// Whether the page asks not to be listed.
    pub noindex: bool,
    /// Why it was not read.
    pub reason: Option<String>,
}

/// The canonical of a page and where it leads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanonicalReport {
    /// The address that was asked for.
    pub url: String,
    /// The address that answered.
    pub final_url: String,
    /// Its status.
    pub status: u16,
    /// The addresses on other sites the redirects led to.
    pub site_redirects: Vec<String>,
    /// What the page says to crawlers in its header and its tags.
    pub robots: Option<String>,
    /// Every canonical the page declares.
    pub declarations: Vec<Declaration>,
    /// The pages the canonical leads through.
    pub chain: Vec<Hop>,
    /// What is right or wrong.
    pub findings: Vec<Finding>,
}

impl Checks {
    /// Reads the canonical of a page and follows it.
    ///
    /// # Errors
    ///
    /// The page cannot be read, or the check reached a limit on the way. The sentence says which.
    pub async fn canonical(&self, page: &Url) -> Result<CanonicalReport, Refused> {
        let budget = Budget::new(&self.reader, limits::PAGE);
        let page = Page::open(page, &budget).await?;
        page.require_html()?;
        let said = Said::by(&page, &budget)?;
        let mut findings = declared_findings(&page.url, &said.canonicals);
        let targets = said.targets();
        let mut way = Way::default();
        if let [target] = targets.as_slice() {
            way = Way::follow(&page, target, &budget).await?;
            findings.extend(way.findings(&page.url));
        }
        let names_another = !targets.is_empty() && (targets.len() > 1 || !way.hops.is_empty());
        if said.is_noindex() && names_another {
            let message = "The page is noindex and also names a canonical. Use one signal.";
            findings.push(Finding::warning("noindex-conflict", message));
        }
        Ok(CanonicalReport {
            url: page.asked.to_string(),
            final_url: page.url.to_string(),
            status: page.answer.status,
            site_redirects: page.other_sites,
            robots: (!said.robots.is_empty()).then_some(said.robots),
            declarations: said.canonicals,
            chain: way.hops,
            findings,
        })
    }
}

/// What a page says about its place in an index.
struct Said {
    canonicals: Vec<Declaration>,
    robots: String,
}

impl Said {
    fn by(page: &Page, budget: &Budget<'_>) -> Result<Self, Failure> {
        // Another kind of answer has no tags, and its headers count.
        let is_page = page.answer.is_html() && page.answer.is_success();
        let markup = if is_page {
            page.answer.text()
        } else {
            String::new()
        };
        let tree = budget.tree(&markup)?;
        let mut canonicals = in_tags(&tree, &page.url);
        canonicals.extend(in_header(page));
        canonicals.truncate(DECLARATIONS);
        Ok(Self {
            canonicals,
            robots: robots(page, &tree),
        })
    }

    /// The different addresses the page names.
    fn targets(&self) -> Vec<String> {
        let mut targets: Vec<String> = Vec::new();
        for target in self
            .canonicals
            .iter()
            .filter_map(|one| one.resolved.as_ref())
        {
            if !targets.contains(target) {
                targets.push(target.clone());
            }
        }
        targets
    }

    fn is_noindex(&self) -> bool {
        let mut words = self
            .robots
            .split(|sign: char| !sign.is_ascii_alphanumeric() && sign != '_');
        words.any(|word| word.eq_ignore_ascii_case("noindex") || word.eq_ignore_ascii_case("none"))
    }
}

fn in_tags(tree: &Tree, page: &Url) -> Vec<Declaration> {
    let base = tree.base(page);
    let in_head: HashSet<_> = tree.in_head("link").map(|link| link.id()).collect();
    let is_canonical = |link: &ElementRef<'_>| {
        let kinds = link.attr("rel").unwrap_or_default().split(is_space);
        kinds
            .into_iter()
            .any(|kind| kind.eq_ignore_ascii_case("canonical"))
    };
    let links = tree.named(&["link"]).filter(is_canonical);
    let links = links.take(DECLARATIONS);
    let declared = links.map(|link| {
        let href = attribute(link.value(), "href");
        Declaration {
            source: DeclaredIn::Html,
            href: href.to_owned(),
            resolved: resolved(href, &base).map(String::from),
            in_head: in_head.contains(&link.id()),
        }
    });
    declared.collect()
}

fn in_header(page: &Page) -> Vec<Declaration> {
    let header = page.answer.header("link").unwrap_or_default();
    let links = IN_HEADER.captures_iter(&header);
    let canonical = links.filter(|link| IS_CANONICAL.is_match(&link[2]));
    let declared = canonical.map(|link| {
        let href = trim(link.get(1).map_or("", |href| href.as_str()));
        Declaration {
            source: DeclaredIn::Header,
            href: href.to_owned(),
            resolved: resolved(href, &page.url).map(String::from),
            in_head: true,
        }
    });
    declared.collect()
}

/// What the page says to crawlers, first in its header.
fn robots(page: &Page, tree: &Tree) -> String {
    let is_for_crawlers = |tag: &ElementRef<'_>| {
        let name = tag.attr("name").unwrap_or_default();
        ["robots", "googlebot"]
            .iter()
            .any(|known| name.eq_ignore_ascii_case(known))
    };
    let tags = tree.named(&["meta"]).filter(is_for_crawlers);
    let said = tags.filter_map(|tag| tag.attr("content").map(str::to_owned));
    let header = page.answer.header("x-robots-tag");
    let said = header.into_iter().chain(said);
    let said: Vec<String> = said.filter(|rules| !rules.is_empty()).collect();
    said.join(", ")
}

fn declared_findings(page: &Url, declared: &[Declaration]) -> Vec<Finding> {
    if declared.is_empty() {
        let message = "No canonical is declared. Search engines will choose one themselves.";
        return vec![Finding::warning("missing", message)];
    }
    let mut findings = Vec::new();
    let named = declared
        .iter()
        .map(|one| one.resolved.as_ref().unwrap_or(&one.href));
    let different = named.collect::<HashSet<_>>().len();
    if different > 1 {
        let message = format!(
            "The page declares {different} different canonicals. Search engines may ignore all of them. Keep one."
        );
        findings.push(Finding::error("conflicting", message));
    } else if declared.len() > 1 {
        let times = declared.len();
        let message = format!("The same canonical is declared {times} times. Keep one.");
        findings.push(Finding::warning("repeated", message));
    }
    for one in declared {
        findings.extend(findings_of(page, one));
    }
    findings
}

fn findings_of(page: &Url, declared: &Declaration) -> Vec<Finding> {
    let shown = cut(&declared.href, SHOWN);
    let target = declared.resolved.as_deref().map(Url::parse);
    let Some(Ok(target)) = target else {
        let message = format!("The canonical \"{shown}\" is not a valid web address.");
        return vec![Finding::error("invalid", message)];
    };
    let mut findings = Vec::new();
    if !declared.in_head {
        let message = "A canonical inside <body> is ignored. Move it into <head>.";
        findings.push(Finding::error("in-body", message));
    }
    if !is_absolute(&declared.href) {
        let message = format!("The canonical \"{shown}\" is relative. Use an absolute address.");
        findings.push(Finding::warning("relative", message));
    }
    if !is_on(&target, &site_of(page)) && !is_on(page, &site_of(&target)) {
        let host = target.host_str().unwrap_or_default();
        let message = format!(
            "The canonical points to another site ({host}). Search engines are asked to index that site instead of this page."
        );
        findings.push(Finding::warning("cross-domain", message));
    }
    if page.scheme() == "https" && target.scheme() == "http" {
        let message = "This HTTPS page names an HTTP canonical. Use the HTTPS address.";
        findings.push(Finding::warning("insecure", message));
    }
    findings
}

fn is_absolute(href: &str) -> bool {
    let scheme = href.split_once("://").map(|(scheme, _)| scheme);
    scheme.is_some_and(|name| {
        ["http", "https"]
            .iter()
            .any(|web| name.eq_ignore_ascii_case(web))
    })
}

/// The pages a canonical leads through.
#[derive(Default)]
struct Way {
    hops: Vec<Hop>,
    /// The page the way comes back to.
    back_to: Option<String>,
}

impl Way {
    async fn follow(page: &Page, target: &str, budget: &Budget<'_>) -> Result<Self, Failure> {
        let mut way = Self::default();
        let mut visited = HashSet::from([page.asked.to_string(), page.url.to_string()]);
        let mut next = Some(target.to_owned());
        while let Some(url) = next.filter(|url| !visited.contains(url)) {
            if way.hops.len() == HOPS {
                break;
            }
            let hop = Hop::read(url, budget).await?;
            visited.insert(hop.url.clone());
            visited.extend(hop.final_url.clone());
            next = hop.leads_on_to().map(str::to_owned);
            way.back_to = next.clone().filter(|url| visited.contains(url));
            way.hops.push(hop);
        }
        Ok(way)
    }

    fn findings(&self, page: &Url) -> Vec<Finding> {
        let Some(target) = self.hops.first() else {
            return vec![Finding::ok("self", "The canonical points to this page.")];
        };
        let mut findings = target.findings();
        if let Some(back_to) = &self.back_to {
            let mut way = vec![page.as_str()];
            way.extend(self.hops.iter().map(|hop| hop.url.as_str()));
            way.push(back_to);
            let message = format!("The canonicals form a loop: {}.", way.join(" > "));
            findings.push(Finding::error("loop", message));
        } else if self.hops.len() > 1 {
            let count = self.hops.len();
            let message = format!(
                "The canonical leads through {count} pages. Point it directly at the final page."
            );
            findings.push(Finding::warning("chain", message));
        }
        findings
    }
}

impl Hop {
    /// Reads a page on the way. A limit of the check ends the whole check; any other failure is told beside the page.
    async fn read(url: String, budget: &Budget<'_>) -> Result<Self, Failure> {
        let start = Url::parse(&url).map_err(|_| Failure::NoAddress)?;
        let page = match Page::open(&start, budget).await {
            Ok(page) => page,
            Err(limit @ Failure::Limit(_)) => return Err(limit),
            Err(failure) => {
                return Ok(Self {
                    url,
                    final_url: None,
                    status: None,
                    canonical: None,
                    noindex: false,
                    reason: Some(failure.sentence().into_owned()),
                });
            }
        };
        let said = Said::by(&page, budget)?;
        Ok(Self {
            url,
            final_url: Some(page.url.to_string()),
            status: Some(page.answer.status),
            noindex: said.is_noindex(),
            canonical: said.targets().into_iter().next(),
            reason: None,
        })
    }

    /// The canonical of this page, unless it names itself.
    fn leads_on_to(&self) -> Option<&str> {
        let canonical = self.canonical.as_deref()?;
        let is_itself = canonical == self.url || Some(canonical) == self.final_url.as_deref();
        (!is_itself).then_some(canonical)
    }

    /// What is wrong with the page a canonical points to.
    fn findings(&self) -> Vec<Finding> {
        let mut findings = Vec::new();
        if let Some(reason) = &self.reason {
            let message = format!("The canonical target could not be read: {reason}");
            findings.push(Finding::error("target-unreachable", message));
        }
        if let Some(status) = self.status.filter(|status| !(200..300).contains(status)) {
            let message = format!(
                "The canonical target returns HTTP {status}. Point the canonical at a live page."
            );
            findings.push(Finding::error("target-status", message));
        }
        if let Some(last) = self.final_url.as_ref().filter(|last| **last != self.url) {
            let message = format!(
                "The canonical target redirects to {last}. Point the canonical at the final address."
            );
            findings.push(Finding::warning("target-redirects", message));
        }
        if self.noindex {
            let message = "The canonical target is marked noindex, so neither page may be indexed.";
            findings.push(Finding::error("target-noindex", message));
        }
        findings
    }
}
