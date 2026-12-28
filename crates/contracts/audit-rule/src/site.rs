// SPDX-License-Identifier: Apache-2.0
//! What a site says about all of its pages: its rules for crawlers and its sitemaps.

use std::collections::{HashMap, HashSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::{FoundBy, Outcome, Page, RobotsMark};

/// The file of rules for crawlers of one host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RobotsFile {
    /// Its address.
    pub address: Url,
    /// The status it answered with. None: no answer came.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// Whether the host could not say what may be read, so the crawl read nothing of it.
    pub is_closed: bool,
    /// The addresses of sitemaps it names, as they were written.
    pub sitemaps: Vec<String>,
    /// Whether it has rules for this crawler by its name.
    pub names_crawler: bool,
}

/// What a sitemap holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ListKind {
    /// Pages.
    Pages,
    /// Other sitemaps.
    Lists,
}

/// One sitemap, as the crawl read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SitemapList {
    /// Its address.
    pub address: Url,
    /// The index that names it. None: the rules for crawlers, the person, or the usual place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub named_by: Option<Url>,
    /// The status it answered with. None: no answer came, or it was never asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// What it holds. None: it cannot be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ListKind>,
    /// Its entries.
    pub entries: u32,
    /// Entries that name a page of another site, or one the crawl may not read.
    pub outside: u32,
    /// Entries that name no address that can be read.
    pub unreadable: u32,
    /// Why it cannot be read, or why it was not read to its end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// A page in the check of a whole site: what the rules of a site compare, without the rest of the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SitePage {
    /// The address that was asked.
    pub asked: Url,
    /// The address that answered.
    pub address: Url,
    /// The last status. None: no answer came.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// How reading it ended.
    pub outcome: Outcome,
    /// How it was found.
    pub found_by: FoundBy,
    /// Links from the start. None: only a sitemap names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<u16>,
    /// Whether a sitemap names it.
    pub listed: bool,
    /// Where it redirects, when the crawl did not follow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leads_to: Option<String>,
    /// Whether it asks to stay out of search results.
    pub keeps_out: bool,
    /// Its first title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Its first description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The fingerprint of its main text, when it has words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_hash: Option<String>,
    /// The fingerprint of nearly equal texts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub likeness: Option<String>,
    /// The words of its main text.
    pub words: u32,
    /// Its first canonical address that can be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical: Option<Url>,
    /// Its pages in other languages.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternates: Vec<Language>,
    /// The pages of the check it links to, by their place in [`SiteCheck::pages`], each once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<u32>,
}

/// A page in another language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Language {
    /// The language, as written.
    pub language: String,
    /// The address.
    pub address: Url,
}

impl SitePage {
    /// The page without its links.
    #[must_use]
    pub fn of(page: &Page) -> Self {
        let document = page.document.as_ref();
        let first = |list: Option<&Vec<String>>| list.and_then(|list| list.first().cloned());
        let text = document.map(|document| &document.text);
        let has_words = text.is_some_and(|text| text.words > 0);
        let alternates = document.map(|document| document.alternates.iter());
        let alternates = alternates.into_iter().flatten().filter_map(|alternate| {
            let address = alternate.address.clone()?;
            Some(Language {
                language: alternate.language.clone(),
                address,
            })
        });
        let canonicals = document.map(|document| document.canonicals.iter());
        let mut canonicals = canonicals.into_iter().flatten();
        Self {
            asked: page.asked.clone(),
            address: page.address.clone(),
            status: page.status(),
            outcome: page.outcome,
            found_by: page.found_by,
            depth: page.depth,
            listed: page.listed,
            leads_to: page.leads_to.clone(),
            keeps_out: document
                .is_some_and(|document| document.robots.iter().any(RobotsMark::keeps_out)),
            title: first(document.map(|document| &document.titles)),
            description: first(document.map(|document| &document.descriptions)),
            text_hash: text.filter(|_| has_words).map(|text| text.hash.clone()),
            likeness: text.filter(|_| has_words).map(|text| text.likeness.clone()),
            words: text.map_or(0, |text| text.words),
            canonical: canonicals.find_map(|canonical| canonical.address.clone()),
            alternates: alternates.collect(),
            links: Vec::new(),
        }
    }

    /// Whether search engines may show it: read, not kept out, and its own canonical address.
    #[must_use]
    pub fn is_indexable(&self) -> bool {
        let is_own = self
            .canonical
            .as_ref()
            .is_none_or(|canonical| same_page(canonical, &self.address));
        self.outcome == Outcome::Read
            && self
                .status
                .is_some_and(|status| (200..300).contains(&status))
            && !self.keeps_out
            && is_own
    }
}

/// Whether two addresses name one page: equal without their fragments.
#[must_use]
pub fn same_page(one: &Url, other: &Url) -> bool {
    one[..url::Position::AfterQuery] == other[..url::Position::AfterQuery]
}

/// The check of one page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PageCheck {
    /// The page.
    pub page: Page,
}

/// The check of a whole site, after its crawl.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct SiteCheck {
    /// Every page the crawl read, redirects and refusals included.
    pub pages: Vec<SitePage>,
    /// The rules for crawlers of the first host. None: the crawl did not read them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub robots: Option<RobotsFile>,
    /// Every sitemap the crawl read. Empty: it read none, or found none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sitemaps: Vec<SitemapList>,
    /// Whether the crawl read sitemaps at all.
    pub reads_sitemaps: bool,
    /// Whether the crawl read every page it found. A cut crawl leaves pages out, so rules that look for what is
    /// missing say less.
    pub is_complete: bool,
}

/// Builds the check of a site: first every page, then the links between them.
#[derive(Debug, Default)]
pub struct SiteBuilder {
    check: SiteCheck,
    places: HashMap<String, u32>,
    links: HashSet<(u32, u32)>,
}

impl SiteBuilder {
    /// A check with these facts of the site and no page yet.
    #[must_use]
    pub fn new(
        robots: Option<RobotsFile>,
        sitemaps: Vec<SitemapList>,
        reads_sitemaps: bool,
        is_complete: bool,
    ) -> Self {
        Self {
            check: SiteCheck {
                pages: Vec::new(),
                robots,
                sitemaps,
                reads_sitemaps,
                is_complete,
            },
            places: HashMap::new(),
            links: HashSet::new(),
        }
    }

    /// Adds a page and says its place.
    pub fn page(&mut self, page: SitePage) -> u32 {
        let place = u32::try_from(self.check.pages.len()).unwrap_or(u32::MAX);
        self.places.entry(key(&page.asked)).or_insert(place);
        self.places.entry(key(&page.address)).or_insert(place);
        self.check.pages.push(page);
        place
    }

    /// The place of the page with this address, asked or answered.
    #[must_use]
    pub fn place_of(&self, address: &Url) -> Option<u32> {
        self.places.get(&key(address)).copied()
    }

    /// Adds a link from the page at `from` to an address. A link to an address the crawl did not read is left out, and
    /// so is a second link to the same page.
    pub fn link(&mut self, from: u32, to: &Url) {
        let Some(to) = self.place_of(to) else {
            return;
        };
        let Some(page) = self.check.pages.get_mut(from as usize) else {
            return;
        };
        if to != from && self.links.insert((from, to)) {
            page.links.push(to);
        }
    }

    /// The check of every page of a crawl, with the links between them.
    #[must_use]
    pub fn of_pages(mut self, pages: &[Page]) -> SiteCheck {
        for page in pages {
            self.page(SitePage::of(page));
        }
        for (from, page) in pages.iter().enumerate() {
            let from = u32::try_from(from).unwrap_or(u32::MAX);
            let links = page.document.iter().flat_map(|document| &document.links);
            for link in links.filter(|link| link.is_inside) {
                self.link(from, &link.address);
            }
        }
        self.check
    }

    /// The check.
    #[must_use]
    pub fn finish(self) -> SiteCheck {
        self.check
    }
}

fn key(address: &Url) -> String {
    address[..url::Position::AfterQuery].to_owned()
}
