// SPDX-License-Identifier: Apache-2.0
//! The rules that compare the pages of a whole site.

use std::collections::{BTreeMap, HashMap};

use ever_pinler_audit_rule_api::{Issue, ListKind, Outcome, SiteCheck, SitePage, same_page};
use url::Url;

use crate::book::{self, Text};
use crate::words::{count, quote};

/// How many other pages an issue names.
const RELATED: usize = 10;
/// The most bits two nearly equal texts differ in.
const NEARLY: u32 = 3;
/// The fewest words a text needs to be compared with others.
const FEWEST_WORDS: u32 = 50;
/// The most pages one page is compared with for nearly equal texts.
const MOST_COMPARED: usize = 1_000;

/// The issues of the whole site, in the order of the rules.
pub(crate) fn check(site: &SiteCheck) -> Vec<Issue> {
    let mut found = Found::new(site);
    found.same(
        &book::TITLE_DUPLICATE,
        |page| page.title.as_deref(),
        "title",
    );
    found.same(
        &book::DESCRIPTION_DUPLICATE,
        |page| page.description.as_deref(),
        "description",
    );
    found.same_text();
    found.nearly_same_text();
    found.orphans();
    found.links();
    found.one_link();
    found.canonicals();
    found.languages();
    found.sitemaps();
    found.robots();
    found.issues
}

struct Found<'a> {
    site: &'a SiteCheck,
    places: HashMap<String, usize>,
    linked_from: Vec<Vec<u32>>,
    issues: Vec<Issue>,
}

fn key(address: &Url) -> String {
    address[..url::Position::AfterQuery].to_owned()
}

/// Whether a page fails: an error status, no answer, or redirects that lead nowhere.
fn is_broken(page: &SitePage) -> bool {
    let failed = matches!(
        page.outcome,
        Outcome::NoAnswer
            | Outcome::RedirectLoop
            | Outcome::TooManyRedirects
            | Outcome::BrokenRedirect
    );
    failed || page.status.is_some_and(|status| status >= 400)
}

/// Whether the address that was asked is not the page: it redirects.
fn is_redirect(page: &SitePage) -> bool {
    let moved = !same_page(&page.asked, &page.address);
    let says_so = page
        .status
        .is_some_and(|status| (300..400).contains(&status));
    !is_broken(page) && (moved || says_so || page.outcome == Outcome::Redirected)
}

fn what_failed(page: &SitePage) -> String {
    match (page.outcome, page.status) {
        (Outcome::RedirectLoop, _) => "its redirects go round in a loop".to_owned(),
        (Outcome::TooManyRedirects, _) => "it redirects too often".to_owned(),
        (Outcome::BrokenRedirect, _) => "its redirect names no address".to_owned(),
        (_, Some(status)) => format!("it answers HTTP {status}"),
        _ => "it gives no answer".to_owned(),
    }
}

impl<'a> Found<'a> {
    fn new(site: &'a SiteCheck) -> Self {
        let mut places = HashMap::new();
        for (place, page) in site.pages.iter().enumerate() {
            places.entry(key(&page.asked)).or_insert(place);
            places.entry(key(&page.address)).or_insert(place);
        }
        let mut linked_from = vec![Vec::new(); site.pages.len()];
        for (from, page) in site.pages.iter().enumerate() {
            let from = u32::try_from(from).unwrap_or(u32::MAX);
            for to in &page.links {
                if let Some(list) = linked_from.get_mut(*to as usize) {
                    list.push(from);
                }
            }
        }
        Self {
            site,
            places,
            linked_from,
            issues: Vec::new(),
        }
    }

    fn page_at(&self, address: &Url) -> Option<&'a SitePage> {
        let place = *self.places.get(&key(address))?;
        self.site.pages.get(place)
    }

    fn add(&mut self, rule: &Text, page: &SitePage, evidence: impl Into<String>) -> &mut Issue {
        self.issues.push(rule.issue(&page.address, evidence));
        let last = self.issues.len() - 1;
        &mut self.issues[last]
    }

    fn indexable(&self) -> impl Iterator<Item = (usize, &'a SitePage)> + 'a {
        self.site
            .pages
            .iter()
            .enumerate()
            .filter(|(_, page)| page.is_indexable())
    }

    /// Pages that share a title or a description.
    fn same(&mut self, rule: &Text, field: impl Fn(&SitePage) -> Option<&str>, name: &str) {
        let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (place, page) in self.indexable() {
            let value = field(page).map(str::trim).filter(|value| !value.is_empty());
            if let Some(value) = value {
                groups.entry(value.to_lowercase()).or_default().push(place);
            }
        }
        for places in groups.values().filter(|places| places.len() > 1) {
            for &place in places {
                let page = &self.site.pages[place];
                let value = field(page).unwrap_or_default().trim().to_owned();
                let evidence = format!(
                    "{} have the {name} {}.",
                    count(places.len(), "page", "pages"),
                    quote(&value)
                );
                let related = self.others(places, place);
                self.add(rule, page, evidence).related = related;
            }
        }
    }

    fn others(&self, places: &[usize], place: usize) -> Vec<Url> {
        let others = places.iter().filter(|other| **other != place);
        others
            .take(RELATED)
            .map(|other| self.site.pages[*other].address.clone())
            .collect()
    }

    fn same_text(&mut self) {
        let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (place, page) in self.indexable() {
            if let Some(hash) = page.text_hash.as_deref() {
                groups.entry(hash).or_default().push(place);
            }
        }
        let groups: Vec<Vec<usize>> = groups
            .into_values()
            .filter(|places| places.len() > 1)
            .collect();
        for places in groups {
            for &place in &places {
                let page = &self.site.pages[place];
                let evidence = format!(
                    "{} have the same main text of {}.",
                    count(places.len(), "page", "pages"),
                    count(page.words as usize, "word", "words")
                );
                let related = self.others(&places, place);
                self.add(&book::CONTENT_DUPLICATE, page, evidence).related = related;
            }
        }
    }

    /// Pages whose fingerprints of likeness differ in at most a few bits. Two such fingerprints share at least one of
    /// four quarters, so only pages that share a quarter are compared.
    fn nearly_same_text(&mut self) {
        let mut prints = Vec::new();
        for (place, page) in self.indexable() {
            let print = page
                .likeness
                .as_deref()
                .and_then(|text| u64::from_str_radix(text, 16).ok());
            if let Some(print) = print.filter(|_| page.words >= FEWEST_WORDS) {
                prints.push((place, print));
            }
        }
        let mut buckets: HashMap<(u8, u16), Vec<usize>> = HashMap::new();
        for (index, (_, print)) in prints.iter().enumerate() {
            for quarter in 0..4u8 {
                let piece = u16::try_from((print >> (u32::from(quarter) * 16)) & 0xffff)
                    .unwrap_or_default();
                buckets.entry((quarter, piece)).or_default().push(index);
            }
        }
        let mut near: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (index, (place, print)) in prints.iter().enumerate() {
            let mut compared = 0;
            for quarter in 0..4u8 {
                let piece = u16::try_from((print >> (u32::from(quarter) * 16)) & 0xffff)
                    .unwrap_or_default();
                let bucket = buckets
                    .get(&(quarter, piece))
                    .map_or(&[][..], Vec::as_slice);
                for &other in bucket
                    .iter()
                    .filter(|other| **other != index)
                    .take(MOST_COMPARED - compared.min(MOST_COMPARED))
                {
                    compared += 1;
                    let (other_place, other_print) = prints[other];
                    let differs = (print ^ other_print).count_ones();
                    let same_text =
                        self.site.pages[*place].text_hash == self.site.pages[other_place].text_hash;
                    let list = near.entry(*place).or_default();
                    if differs <= NEARLY && !same_text && !list.contains(&other_place) {
                        list.push(other_place);
                    }
                }
            }
        }
        for (place, others) in near.into_iter().filter(|(_, others)| !others.is_empty()) {
            let page = &self.site.pages[place];
            let evidence = format!(
                "Its main text is nearly the same as that of {}.",
                count(others.len(), "other page", "other pages")
            );
            let related = others
                .iter()
                .take(RELATED)
                .map(|other| self.site.pages[*other].address.clone())
                .collect();
            self.add(&book::CONTENT_NEAR_DUPLICATE, page, evidence)
                .related = related;
        }
    }

    fn orphans(&mut self) {
        let site = self.site;
        for (place, page) in site.pages.iter().enumerate() {
            let is_orphan = page.depth.is_none()
                && page.outcome == Outcome::Read
                && self.linked_from[place].is_empty();
            if is_orphan {
                self.add(
                    &book::ORPHAN,
                    page,
                    "Only the sitemap names it: no page the crawl read links to it.",
                );
            }
        }
    }

    fn links(&mut self) {
        let site = self.site;
        for page in &site.pages {
            for &to in &page.links {
                let Some(target) = site.pages.get(to as usize) else {
                    continue;
                };
                if is_broken(target) {
                    let evidence =
                        format!("It links to {}, and {}.", target.asked, what_failed(target));
                    let issue = self.add(&book::LINK_BROKEN, page, evidence);
                    issue.part = Some(target.asked.to_string());
                    issue.related = vec![target.asked.clone()];
                } else if is_redirect(target) {
                    let to = target
                        .leads_to
                        .clone()
                        .unwrap_or_else(|| target.address.to_string());
                    let evidence =
                        format!("It links to {}, which redirects to {to}.", target.asked);
                    let issue = self.add(&book::LINK_TO_REDIRECT, page, evidence);
                    issue.part = Some(target.asked.to_string());
                    issue.related = vec![target.asked.clone()];
                }
            }
        }
    }

    fn one_link(&mut self) {
        let site = self.site;
        for (place, page) in site.pages.iter().enumerate() {
            let from = &self.linked_from[place];
            let is_inner = page.depth.is_some_and(|depth| depth > 0);
            if is_inner && from.len() == 1 && page.is_indexable() {
                let linker = &site.pages[from[0] as usize].address;
                let evidence = format!("Only {linker} links to it.");
                self.add(&book::ONE_LINK, page, evidence).related = vec![linker.clone()];
            }
        }
    }

    fn canonicals(&mut self) {
        let site = self.site;
        for page in site
            .pages
            .iter()
            .filter(|page| page.outcome == Outcome::Read)
        {
            let Some(canonical) = page.canonical.as_ref() else {
                continue;
            };
            if same_page(canonical, &page.address) {
                continue;
            }
            let Some(target) = self.page_at(canonical) else {
                continue;
            };
            let (rule, evidence) = if is_broken(target) {
                (
                    &book::CANONICAL_BROKEN,
                    format!("It names {canonical}, and {}.", what_failed(target)),
                )
            } else if is_redirect(target) {
                (
                    &book::CANONICAL_TO_REDIRECT,
                    format!("It names {canonical}, which redirects."),
                )
            } else if target.keeps_out {
                (
                    &book::CANONICAL_TO_NOINDEX,
                    format!("It names {canonical}, which is marked noindex."),
                )
            } else if target
                .canonical
                .as_ref()
                .is_some_and(|next| !same_page(next, &target.address))
            {
                let next = target
                    .canonical
                    .as_ref()
                    .map_or_else(String::new, ToString::to_string);
                (
                    &book::CANONICAL_CHAIN,
                    format!("It names {canonical}, which names {next}."),
                )
            } else {
                continue;
            };
            self.add(rule, page, evidence).related = vec![canonical.clone()];
        }
    }

    fn languages(&mut self) {
        let site = self.site;
        for page in site
            .pages
            .iter()
            .filter(|page| page.outcome == Outcome::Read)
        {
            for alternate in &page.alternates {
                if same_page(&alternate.address, &page.address) {
                    continue;
                }
                let Some(target) = self.page_at(&alternate.address) else {
                    continue;
                };
                let address = &alternate.address;
                if is_broken(target) {
                    let evidence = format!(
                        "The page for {} is {address}, and {}.",
                        quote(&alternate.language),
                        what_failed(target)
                    );
                    let issue = self.add(&book::HREFLANG_BROKEN, page, evidence);
                    issue.part = Some(address.to_string());
                    issue.related = vec![address.clone()];
                    continue;
                }
                let names_back = target
                    .alternates
                    .iter()
                    .any(|back| same_page(&back.address, &page.address));
                if target.outcome == Outcome::Read && !names_back {
                    let evidence =
                        format!("{address} does not name this page as one of its languages.");
                    let issue = self.add(&book::HREFLANG_NO_RETURN, page, evidence);
                    issue.part = Some(address.to_string());
                    issue.related = vec![address.clone()];
                }
            }
        }
    }

    fn sitemaps(&mut self) {
        let site = self.site;
        if !site.reads_sitemaps {
            return;
        }
        for page in site.pages.iter().filter(|page| page.listed) {
            if is_broken(page) {
                let evidence = format!(
                    "The sitemap names {}, and {}.",
                    page.asked,
                    what_failed(page)
                );
                self.add(&book::SITEMAP_BROKEN_PAGE, page, evidence);
            } else if is_redirect(page) {
                let evidence = format!("The sitemap names {}, which redirects.", page.asked);
                self.add(&book::SITEMAP_REDIRECT, page, evidence);
            } else if page.outcome == Outcome::Read && !page.is_indexable() {
                let why = if page.keeps_out {
                    "is marked noindex"
                } else {
                    "names another canonical address"
                };
                let evidence = format!("The sitemap names {}, which {why}.", page.asked);
                self.add(&book::SITEMAP_NOT_INDEXABLE, page, evidence);
            }
        }
        let lists = &site.sitemaps;
        let has_pages = lists.iter().any(|list| list.kind == Some(ListKind::Pages));
        let all_read = lists.iter().all(|list| list.problem.is_none());
        if has_pages && all_read && site.is_complete {
            let missing = site
                .pages
                .iter()
                .filter(|page| !page.listed && page.depth.is_some() && page.is_indexable());
            for page in missing {
                self.add(
                    &book::SITEMAP_MISSING_PAGE,
                    page,
                    "No sitemap of the site names it.",
                );
            }
        }
        let start = site.pages.first().map(|page| page.address.clone());
        let readable = lists.iter().any(|list| list.kind.is_some());
        if let (false, Some(start)) = (readable, start) {
            let root = start.join("/").unwrap_or(start);
            self.issues.push(book::SITEMAP_NONE.issue(&root, "Neither robots.txt nor the usual address /sitemap.xml leads to a sitemap that can be read."));
        }
        for list in lists {
            if let Some(problem) = &list.problem {
                let mut issue = book::SITEMAP_UNREADABLE.issue(&list.address, problem.clone());
                issue.part = Some(list.address.to_string());
                self.issues.push(issue);
            }
        }
    }

    fn robots(&mut self) {
        let Some(robots) = &self.site.robots else {
            return;
        };
        let address = &robots.address;
        if robots.is_closed {
            let said = robots.status.map_or_else(
                || "it gave no answer".to_owned(),
                |status| format!("it answered HTTP {status}"),
            );
            self.issues.push(book::ROBOTS_UNREACHABLE.issue(
                address,
                format!("The crawl asked for {address}, and {said}."),
            ));
        } else if robots
            .status
            .is_some_and(|status| (400..500).contains(&status))
        {
            let status = robots.status.unwrap_or_default();
            self.issues.push(
                book::ROBOTS_MISSING.issue(address, format!("{address} answers HTTP {status}.")),
            );
        } else if robots.sitemaps.is_empty() {
            self.issues
                .push(book::ROBOTS_NO_SITEMAP.issue(address, "robots.txt has no Sitemap: line."));
        }
    }
}
