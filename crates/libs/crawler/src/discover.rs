// SPDX-License-Identifier: Apache-2.0
//! Finds the sitemaps of a site and reads the pages they name.

use std::collections::{HashSet, VecDeque};
use std::time::Duration;

use ever_pinler_audit_rule_api::{ListKind, SitemapList};
use url::Url;

use crate::address::{self, origin};
use crate::crawler::{Crawler, read_up_to};
use crate::sitemap::{self, Entry};

/// How many sitemaps one crawl reads at most.
pub const MOST_LISTS: usize = 50;
/// How deep indexes of sitemaps are followed.
const DEEPEST_INDEX: u8 = 2;
const ACCEPT: &str = "application/xml,text/xml;q=0.9,*/*;q=0.1";

/// What the sitemaps of a site hold.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SitemapRead {
    /// Every sitemap, in the order it was read.
    pub lists: Vec<SitemapList>,
    /// The pages of the crawl they name.
    pub entries: u64,
    /// Whether every sitemap was read to its end and nothing was left over.
    pub is_complete: bool,
    /// Whether the crawl wanted no more pages, so the sitemaps were not read to their end.
    pub is_full: bool,
}

struct Waiting {
    address: Url,
    named_by: Option<Url>,
    depth: u8,
}

impl Crawler {
    /// Reads the sitemaps of the site of `start`: those `named`, else those its rules for crawlers name, else the one
    /// in the usual place. `each` gets every page of the crawl they name with the date it changed; the same page in
    /// two sitemaps comes twice. When `each` says it wants no more, no other page is handed over and no other sitemap
    /// is read; nor is one after `for_at_most`.
    ///
    /// A sitemap only has to be on the site: the folder and the patterns of the crawl choose pages, not sitemaps.
    pub async fn sitemaps(
        &self,
        start: &Url,
        named: &[Url],
        for_at_most: Duration,
        each: &mut (dyn FnMut(Url, Option<String>) -> bool + Send),
    ) -> SitemapRead {
        let ends = self.clock().now().saturating_add(for_at_most);
        let mut queue: VecDeque<Waiting> = self.first_lists(start, named).await.into();
        let mut seen: HashSet<String> = queue.iter().map(|one| one.address.to_string()).collect();
        let mut read = SitemapRead {
            is_complete: true,
            ..SitemapRead::default()
        };
        while let Some(waiting) = queue.pop_front() {
            let is_late = self.clock().now() >= ends;
            if read.is_full || is_late {
                read.is_complete = false;
                break;
            }
            if read.lists.len() >= MOST_LISTS {
                read.is_complete = false;
                break;
            }
            let mut found = Vec::new();
            let list = self.read_list(&waiting, &mut read, each, &mut found).await;
            read.is_complete &= list.problem.is_none();
            let deeper = waiting.depth + 1;
            for address in found {
                let is_new = seen.insert(address.to_string());
                if !is_new {
                    continue;
                }
                if deeper > DEEPEST_INDEX {
                    read.is_complete = false;
                    continue;
                }
                queue.push_back(Waiting {
                    address,
                    named_by: Some(list.address.clone()),
                    depth: deeper,
                });
            }
            read.lists.push(list);
        }
        read
    }

    async fn first_lists(&self, start: &Url, named: &[Url]) -> Vec<Waiting> {
        let first = |address: Url| Waiting {
            address,
            named_by: None,
            depth: 0,
        };
        if !named.is_empty() {
            return named.iter().cloned().map(first).collect();
        }
        let rules = self.rules(start).await;
        let written = rules.file.sitemaps.iter();
        let listed = written.filter_map(|text| address::read(text, &rules.file.address));
        let listed: Vec<Waiting> = listed.map(first).collect();
        if !listed.is_empty() {
            return listed;
        }
        let usual = Url::parse(&origin(start)).and_then(|site| site.join("/sitemap.xml"));
        usual.into_iter().map(first).collect()
    }

    async fn read_list(
        &self,
        waiting: &Waiting,
        read: &mut SitemapRead,
        each: &mut (dyn FnMut(Url, Option<String>) -> bool + Send),
        lists: &mut Vec<Url>,
    ) -> SitemapList {
        let mut list = SitemapList {
            address: waiting.address.clone(),
            named_by: waiting.named_by.clone(),
            status: None,
            kind: None,
            entries: 0,
            outside: 0,
            unreadable: 0,
            problem: None,
        };
        let body = match self.fetch_list(&waiting.address, &mut list).await {
            Ok(body) => body,
            Err(problem) => {
                list.problem = Some(problem);
                return list;
            }
        };
        let base = list.address.clone();
        let mut take = |kind: ListKind, entry: Entry| {
            list.entries = list.entries.saturating_add(1);
            let address = entry.address.and_then(|text| address::read(&text, &base));
            let Some(address) = address else {
                list.unreadable = list.unreadable.saturating_add(1);
                return;
            };
            if kind == ListKind::Lists {
                if self.scope().is_on_site(&address) {
                    lists.push(address);
                } else {
                    list.outside = list.outside.saturating_add(1);
                }
                return;
            }
            if self.scope().leaves_out(&address).is_some() {
                list.outside = list.outside.saturating_add(1);
                return;
            }
            if read.is_full {
                read.is_complete = false;
                return;
            }
            read.entries += 1;
            read.is_full = !each(address, entry.changed);
        };
        let ended = sitemap::read(&body, &mut take);
        match ended {
            Ok(kind) => list.kind = Some(kind),
            Err(problem) => list.problem = Some(problem.to_string()),
        }
        list
    }

    /// The body of a sitemap, after redirects on the site.
    async fn fetch_list(&self, first: &Url, list: &mut SitemapList) -> Result<Vec<u8>, String> {
        let mut address = first.clone();
        for _ in 0..=self.manners().most_redirects {
            if !self.scope().is_on_site(&address) {
                return Err("The sitemap lies outside the site this crawl reads.".to_owned());
            }
            let rules = self.rules(&address).await;
            let verdict = rules.robots.verdict(&self.manners().robots_name, &address);
            if !verdict.is_allowed {
                return Err("The rules of the site for crawlers leave the sitemap out.".to_owned());
            }
            let turn = self.pace().turn(&origin(&address)).await;
            let request = self.request(address.clone(), ACCEPT, sitemap::MOST_BYTES * 2);
            let opened = self.outbound().open(request).await;
            drop(turn);
            let stream = opened.map_err(|_| "The sitemap could not be read.".to_owned())?;
            list.status = Some(stream.status);
            let next = stream
                .header("location")
                .and_then(|to| address::read(to, &address));
            match next.filter(|_| (300..400).contains(&stream.status)) {
                Some(next) => address = next,
                None if (200..300).contains(&stream.status) => {
                    let (body, is_cut) = read_up_to(stream, sitemap::MOST_BYTES).await;
                    if is_cut {
                        return Err(sitemap::Unreadable::TooLarge.to_string());
                    }
                    return Ok(body);
                }
                None => return Err(format!("Sitemap returned HTTP {}.", stream.status)),
            }
        }
        Err("The sitemap redirects more often than a crawl follows.".to_owned())
    }
}
