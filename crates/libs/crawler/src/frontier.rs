// SPDX-License-Identifier: Apache-2.0
//! The addresses a crawl still reads, nearest to the start first.

use std::collections::{HashSet, VecDeque};

use ever_pinler_audit_rule_api::FoundBy;
use serde::{Deserialize, Serialize};
use url::Url;

/// How far a crawl goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    /// The most addresses that are read, redirects and refusals included.
    pub most_pages: u32,
    /// The most links from the start. The start has depth 0.
    pub deepest: u16,
    /// Whether links marked `nofollow`, and the links of a page that asks so of crawlers, are followed too.
    pub follows_nofollow: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            most_pages: 500,
            deepest: 20,
            follows_nofollow: false,
        }
    }
}

/// One address waiting to be read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waiting {
    /// The address.
    pub address: Url,
    /// How it was found.
    pub found_by: FoundBy,
    /// Links from the start. None: only a sitemap names it.
    pub depth: Option<u16>,
}

/// The addresses a crawl knows: those it read, and those it will read. It keeps a number for each address it knows
/// and only as many addresses as it will still read, so it stays small however large the site is.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Frontier {
    limits: Limits,
    known: HashSet<u64>,
    listed: HashSet<u64>,
    links: VecDeque<Waiting>,
    from_lists: VecDeque<Url>,
    taken: u32,
    is_cut: bool,
}

/// The number a frontier knows an address by, the same in every version, so a saved frontier reads again. Two
/// addresses that differ only in their fragment are one.
fn key(address: &Url) -> u64 {
    let text = &address[..url::Position::AfterQuery];
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl Frontier {
    /// A frontier that begins at these addresses.
    #[must_use]
    pub fn new(limits: Limits, starts: &[Url]) -> Self {
        let mut frontier = Self {
            limits,
            known: HashSet::new(),
            listed: HashSet::new(),
            links: VecDeque::new(),
            from_lists: VecDeque::new(),
            taken: 0,
            is_cut: false,
        };
        for start in starts {
            frontier.add(start.clone(), FoundBy::Start, Some(0));
        }
        frontier
    }

    /// The limits it keeps to.
    #[must_use]
    pub fn limits(&self) -> Limits {
        self.limits
    }

    fn room(&self) -> usize {
        let most = usize::try_from(self.limits.most_pages).unwrap_or(usize::MAX);
        let taken = usize::try_from(self.taken).unwrap_or(usize::MAX);
        most.saturating_sub(taken).saturating_sub(self.links.len())
    }

    /// Adds an address found by a link, or a start. It says whether the address is new and will be read.
    pub fn add(&mut self, address: Url, found_by: FoundBy, depth: Option<u16>) -> bool {
        let is_too_deep = depth.is_some_and(|depth| depth > self.limits.deepest);
        if is_too_deep {
            self.is_cut = true;
            return false;
        }
        if self.known.contains(&key(&address)) {
            return false;
        }
        if self.room() == 0 {
            self.is_cut = true;
            return false;
        }
        self.known.insert(key(&address));
        self.links.push_back(Waiting {
            address,
            found_by,
            depth,
        });
        true
    }

    /// Says that a sitemap names an address. It is read after every address found by links, if there is room. A
    /// frontier keeps no more addresses of sitemaps than the crawl reads pages: past that, the crawl is cut. It says
    /// whether the address was new and kept.
    pub fn list(&mut self, address: Url) -> bool {
        let key = key(&address);
        if self.listed.contains(&key) {
            return false;
        }
        let most = usize::try_from(self.limits.most_pages).unwrap_or(usize::MAX);
        if self.listed.len() >= most {
            self.is_cut = true;
            return false;
        }
        self.listed.insert(key);
        self.from_lists.push_back(address);
        true
    }

    /// Says that the site holds more than the crawl reads.
    pub(crate) fn cut(&mut self) {
        self.is_cut = true;
    }

    /// Whether as many addresses of sitemaps are kept as the crawl reads pages.
    #[must_use]
    pub fn is_full_of_lists(&self) -> bool {
        let most = usize::try_from(self.limits.most_pages).unwrap_or(usize::MAX);
        self.listed.len() >= most
    }

    /// Whether a sitemap names an address.
    #[must_use]
    pub fn is_listed(&self, address: &Url) -> bool {
        self.listed.contains(&key(address))
    }

    /// Takes an address that a redirect leads to. It says false when the crawl reads that address by itself.
    pub fn claim(&mut self, address: &Url) -> bool {
        self.known.insert(key(address))
    }

    /// The next address to read.
    pub fn take(&mut self) -> Option<Waiting> {
        if self.taken >= self.limits.most_pages {
            let is_left = !self.is_empty();
            self.is_cut |= is_left;
            return None;
        }
        let waiting = self.links.pop_front().or_else(|| self.next_listed())?;
        self.taken += 1;
        Some(waiting)
    }

    fn knows(&self, address: &Url) -> bool {
        self.known.contains(&key(address))
    }

    fn next_listed(&mut self) -> Option<Waiting> {
        while let Some(address) = self.from_lists.pop_front() {
            if self.known.insert(key(&address)) {
                return Some(Waiting {
                    address,
                    found_by: FoundBy::Sitemap,
                    depth: None,
                });
            }
        }
        None
    }

    /// How many addresses were taken to be read.
    #[must_use]
    pub fn taken(&self) -> u32 {
        self.taken
    }

    /// Whether nothing is left to read.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.links.is_empty() && self.from_lists.iter().all(|one| self.knows(one))
    }

    /// How many addresses wait to be read.
    #[must_use]
    pub fn left(&self) -> u32 {
        let from_lists = self.from_lists.iter().filter(|one| !self.knows(one));
        let left = self.links.len().saturating_add(from_lists.count());
        u32::try_from(left).unwrap_or(u32::MAX)
    }

    /// Whether the site holds more than the limits let the crawl read.
    #[must_use]
    pub fn is_cut(&self) -> bool {
        self.is_cut || (self.is_at_limit() && !self.is_empty())
    }

    /// Whether the crawl read all it may: nothing is left, or it took as many addresses as it reads.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.is_at_limit() || self.is_empty()
    }

    fn is_at_limit(&self) -> bool {
        self.taken >= self.limits.most_pages
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(path: &str) -> Url {
        Url::parse("https://example.com/")
            .and_then(|site| site.join(path))
            .expect("an address")
    }

    fn limits(most_pages: u32, deepest: u16) -> Limits {
        Limits {
            most_pages,
            deepest,
            follows_nofollow: false,
        }
    }

    fn drain(frontier: &mut Frontier) -> Vec<String> {
        std::iter::from_fn(|| frontier.take())
            .map(|waiting| waiting.address.path().to_owned())
            .collect()
    }

    #[test]
    fn links_come_before_sitemaps_and_each_address_comes_once() {
        let mut frontier = Frontier::new(limits(10, 5), &[page("/")]);
        frontier.list(page("/listed"));
        frontier.list(page("/a"));
        assert!(frontier.add(page("/a"), FoundBy::Link, Some(1)));
        assert!(!frontier.add(page("/a#part"), FoundBy::Link, Some(1)));
        assert!(frontier.add(page("/b"), FoundBy::Link, Some(1)));
        assert_eq!(drain(&mut frontier), ["/", "/a", "/b", "/listed"]);
        assert!(frontier.is_listed(&page("/a")));
        assert!(frontier.is_empty());
        assert!(!frontier.is_cut());
    }

    #[test]
    fn it_keeps_no_more_than_it_reads() {
        let mut frontier = Frontier::new(limits(3, 5), &[page("/")]);
        for number in 0..100 {
            frontier.add(page(&format!("/{number}")), FoundBy::Link, Some(1));
        }
        assert_eq!(drain(&mut frontier), ["/", "/0", "/1"]);
        assert!(frontier.is_cut());
        assert_eq!(frontier.taken(), 3);
    }

    #[test]
    fn it_keeps_no_more_addresses_of_sitemaps_than_it_reads() {
        let mut frontier = Frontier::new(limits(3, 5), &[page("/")]);
        assert!(frontier.list(page("/a")));
        assert!(!frontier.list(page("/a")));
        assert!(frontier.list(page("/b")));
        assert!(!frontier.is_cut());
        assert!(frontier.list(page("/c")));
        assert!(frontier.is_full_of_lists());
        assert!(!frontier.list(page("/d")));
        assert!(frontier.is_cut());
        assert_eq!(frontier.left(), 4);
        let saved = serde_json::to_string(&frontier).expect("saved");
        assert!(saved.len() < 400, "{saved}");
        assert_eq!(drain(&mut frontier), ["/", "/a", "/b"]);
        assert_eq!(frontier.left(), 1);
        assert!(frontier.is_over());
    }

    #[test]
    fn a_frontier_at_its_limit_is_over_and_cut_when_addresses_wait() {
        let mut frontier = Frontier::new(limits(2, 5), &[page("/")]);
        frontier.list(page("/a"));
        frontier.list(page("/b"));
        assert!(!frontier.is_over());
        assert_eq!(drain(&mut frontier), ["/", "/a"]);
        assert!(frontier.is_over());
        assert!(frontier.is_cut(), "/b waits");
        let mut whole = Frontier::new(limits(2, 5), &[page("/")]);
        whole.list(page("/a"));
        assert_eq!(drain(&mut whole), ["/", "/a"]);
        assert!(whole.is_over());
        assert!(!whole.is_cut());
    }

    #[test]
    fn deep_pages_are_left_out() {
        let mut frontier = Frontier::new(limits(10, 1), &[page("/")]);
        assert!(!frontier.add(page("/deep"), FoundBy::Link, Some(2)));
        assert!(frontier.is_cut());
    }

    #[test]
    fn a_redirect_target_is_claimed_once() {
        let mut frontier = Frontier::new(limits(10, 1), &[page("/")]);
        assert!(!frontier.claim(&page("/")));
        assert!(frontier.claim(&page("/new")));
        assert!(!frontier.add(page("/new"), FoundBy::Link, Some(1)));
    }

    #[test]
    fn it_can_be_saved_and_read_again() {
        let mut frontier = Frontier::new(limits(10, 3), &[page("/")]);
        frontier.add(page("/a"), FoundBy::Link, Some(1));
        let saved = serde_json::to_string(&frontier).expect("saved");
        let mut again: Frontier = serde_json::from_str(&saved).expect("read again");
        assert_eq!(drain(&mut again), ["/", "/a"]);
    }
}
