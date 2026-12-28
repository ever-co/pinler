// SPDX-License-Identifier: Apache-2.0
//! The crawl of a whole site, in rounds of a few pages, so a crawl can stop between two rounds and go on later.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use ever_pinler_audit_rule_api::{Document, FoundBy, Page, RobotsFile, RobotsMark};
use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use url::Url;

use crate::crawler::Crawler;
use crate::discover::SitemapRead;
use crate::frontier::{Frontier, Limits, Waiting};
use crate::scope::Scope;

/// How a crawl begins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    /// The first addresses.
    pub addresses: Vec<Url>,
    /// The sitemaps a person named. Empty: those the site names.
    pub sitemaps: Vec<Url>,
    /// Whether the pages the sitemaps name are read too.
    pub reads_sitemaps: bool,
    /// How far the crawl goes.
    pub limits: Limits,
    /// The longest the sitemaps are read. Those left after it are not read.
    pub sitemaps_for_at_most: Duration,
}

/// What a crawl knows before it reads the first page.
#[derive(Debug, Clone)]
pub struct Begun {
    /// The addresses to read.
    pub frontier: Frontier,
    /// The rules for crawlers of the first host.
    pub robots: Option<RobotsFile>,
    /// What the sitemaps hold.
    pub sitemaps: SitemapRead,
}

impl Crawler {
    /// Reads the rules for crawlers and the sitemaps of the site, and plans the crawl.
    pub async fn begin(&self, start: &Start) -> Begun {
        let mut frontier = Frontier::new(start.limits, &start.addresses);
        let Some(first) = start.addresses.first() else {
            return Begun {
                frontier,
                robots: None,
                sitemaps: SitemapRead::default(),
            };
        };
        let robots = self.rules(first).await.file;
        let mut sitemaps = SitemapRead::default();
        if start.reads_sitemaps {
            let mut list = |address: Url, _changed: Option<String>| {
                frontier.list(address);
                !frontier.is_full_of_lists()
            };
            let time = start.sitemaps_for_at_most;
            sitemaps = self.sitemaps(first, &start.sitemaps, time, &mut list).await;
            if sitemaps.is_full && !sitemaps.is_complete {
                frontier.cut();
            }
        }
        Begun {
            frontier,
            robots: Some(robots),
            sitemaps,
        }
    }

    /// Reads up to `most` addresses of the frontier, as many at once as the speed allows, and adds the links of
    /// every page to it. Pages come in the order they end. No address is taken after `for_at_most`: the pages that
    /// were begun by then are read to their end, and the others stay in the frontier for the next round.
    pub async fn walk(
        &self,
        frontier: &mut Frontier,
        most: u32,
        for_at_most: Duration,
    ) -> Vec<Page> {
        let limits = frontier.limits();
        let ends = self.clock().now().saturating_add(for_at_most);
        let shared = Mutex::new(frontier);
        let claim = |address: &Url| lock(&shared).claim(address);
        let at_once = usize::from(self.pace().speed().parallel.max(1));
        let mut running = FuturesUnordered::new();
        let mut pages = Vec::new();
        let mut started = 0;
        loop {
            while running.len() < at_once && started < most && self.clock().now() < ends {
                let Some(waiting) = lock(&shared).take() else {
                    break;
                };
                started += 1;
                let Waiting {
                    address,
                    found_by,
                    depth,
                } = waiting;
                running.push(self.visit(address, found_by, depth, &claim));
            }
            let Some(mut page) = running.next().await else {
                break;
            };
            let mut frontier = lock(&shared);
            page.listed = frontier.is_listed(&page.asked) || frontier.is_listed(&page.address);
            follow(&mut frontier, &page, limits, self);
            drop(frontier);
            pages.push(page);
        }
        pages
    }
}

fn lock<'a, 'b>(
    shared: &'a Mutex<&'b mut Frontier>,
) -> std::sync::MutexGuard<'a, &'b mut Frontier> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Adds the addresses a page leads to: its links, its canonical address and its pages in other languages. Only those
/// the crawl may read are added, so an address it would leave out uses none of its pages.
fn follow(frontier: &mut Frontier, page: &Page, limits: Limits, crawler: &Crawler) {
    let Some(document) = &page.document else {
        return;
    };
    let depth = page.depth.map(|depth| depth.saturating_add(1));
    let name = &crawler.manners().robots_name;
    if limits.follows_nofollow || !asks_no_following(document, name) {
        let links = document.links.iter().filter(|link| link.is_inside);
        let followed = links.filter(|link| limits.follows_nofollow || !link.nofollow);
        for link in followed {
            frontier.add(link.address.clone(), FoundBy::Link, depth);
        }
    }
    let canonicals = document
        .canonicals
        .iter()
        .filter_map(|one| one.address.as_ref());
    let alternates = document
        .alternates
        .iter()
        .filter_map(|one| one.address.as_ref());
    let scope: &Scope = crawler.scope();
    for address in canonicals.chain(alternates) {
        let is_same_host = page.address.host_str() == address.host_str();
        if is_same_host && scope.leaves_out(address).is_none() {
            frontier.add(address.clone(), FoundBy::Link, depth);
        }
    }
}

fn asks_no_following(document: &Document, crawler: &str) -> bool {
    let marks = document.robots.iter();
    let mut for_us = marks.filter(|mark| {
        mark.crawler.eq_ignore_ascii_case("robots") || mark.crawler.eq_ignore_ascii_case(crawler)
    });
    for_us.any(RobotsMark::follows_none)
}
