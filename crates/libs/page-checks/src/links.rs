// SPDX-License-Identifier: Apache-2.0
//! Whether the links of a page, or of a few pages of a site, still lead somewhere.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Mutex, PoisonError};

use ever_pinler_page_reader::address::{is_on, led_to, site_of};
use ever_pinler_page_reader::html::{attribute, resolved, text_of};
use ever_pinler_page_reader::{Budget, Failure, Site, Wanted};
use futures_util::future::join_all;
use serde::Serialize;
use url::Url;

use crate::page::Page;
use crate::{Checks, Refused, limits, most};

/// How many links are asked at once.
const AT_ONCE: usize = 8;
/// How many redirects of a link are followed.
const REDIRECTS: u32 = 5;
/// How many requests one other site gets. A page lists whatever links its author wants.
const TO_ANOTHER_SITE: u32 = 50;
/// How much of the text of a link is kept, in units of UTF-16.
const LONGEST_TEXT: usize = 120;
/// How many of the pages with the same link are named.
const FOUND_ON: usize = 5;

const LINK: Wanted = Wanted {
    accept: "*/*",
    body: None,
};

const ENOUGH_ASKED: &str =
    "This check already sent 50 requests to that site, the most it sends to one other site.";
const ENOUGH_ASKED_NOTE: &str = "One check sends at most 50 requests to the same other site, so some links to it were not checked.";
const STOPPED_NOTE: &str =
    "The time or request limit stopped the check before every link was tested.";

/// How much of a site is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Breadth {
    /// The links of one page.
    Page,
    /// The links of the first pages of a site.
    Site,
}

/// What became of a link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum Outcome {
    /// It works.
    #[serde(rename = "ok")]
    Ok,
    /// It works, and leads through other addresses.
    #[serde(rename = "redirected")]
    Redirected,
    /// It leads to an error.
    #[serde(rename = "broken")]
    Broken,
    /// The site refuses programs, so a person has to look.
    #[serde(rename = "blocked")]
    Blocked,
    /// No answer came.
    #[serde(rename = "error")]
    Error,
    /// A limit of the check was reached before.
    #[serde(rename = "not checked")]
    NotChecked,
}

/// A page whose links were read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PageRead {
    /// Its address.
    pub url: String,
    /// Its status.
    pub status: Option<u16>,
    /// How many links it added.
    pub links: usize,
    /// Why its links were not read.
    pub reason: Option<String>,
}

/// The answer of a link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Checked {
    status: Option<u16>,
    final_url: Option<String>,
    redirects: u32,
    outcome: Outcome,
    reason: Option<String>,
}

/// A link and its answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckedLink {
    /// Its address, without the part after `#`.
    pub url: String,
    /// The last status.
    pub status: Option<u16>,
    /// The address that answered.
    pub final_url: Option<String>,
    /// How many redirects led there.
    pub redirects: u32,
    /// What became of it.
    pub outcome: Outcome,
    /// Why, in a sentence.
    pub reason: Option<String>,
    /// The text of the first link to it.
    pub text: String,
    /// Whether it stays on the site.
    pub internal: bool,
    /// The first pages it was found on.
    pub found_on: Vec<String>,
}

/// How many links had each outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// All links.
    pub total: usize,
    /// Links that work.
    pub ok: usize,
    /// Links that lead through other addresses.
    pub redirected: usize,
    /// Links to an error.
    pub broken: usize,
    /// Links a person has to look at.
    pub blocked: usize,
    /// Links without an answer.
    pub errors: usize,
    /// Links nobody asked.
    pub not_checked: usize,
    /// Links that are none of the web, such as mail addresses.
    pub skipped: usize,
}

/// How far the check went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkLimits {
    /// The most links it checks.
    pub links: usize,
    /// The most pages it reads.
    pub pages: usize,
    /// Whether the site has more pages.
    pub pages_limited: bool,
}

/// The links of a page or a site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrokenLinks {
    /// The address that was asked for.
    pub url: String,
    /// The address that answered.
    pub final_url: String,
    /// How much of the site was checked.
    pub scope: Breadth,
    /// The pages whose links were read.
    pub pages: Vec<PageRead>,
    /// The links in the order they were found, each once.
    pub links: Vec<CheckedLink>,
    /// How many had each outcome.
    pub summary: Summary,
    /// How far the check went.
    pub limits: LinkLimits,
    /// What a person should know about the result.
    pub notes: Vec<String>,
}

impl Checks {
    /// Checks the links of a page, or of up to so many pages of its site. The number of pages counts for a site only.
    ///
    /// # Errors
    ///
    /// The first page cannot be read, or the number of pages is out of range. The sentence says which.
    pub async fn broken_links(
        &self,
        start: &Url,
        breadth: Breadth,
        pages: usize,
    ) -> Result<BrokenLinks, Refused> {
        let (limits, links, pages) = match breadth {
            Breadth::Page => (limits::PAGE, most::LINKS_OF_A_PAGE, 1),
            Breadth::Site => (limits::SITE, most::LINKS_OF_A_SITE, pages),
        };
        if !(1..=most::PAGES).contains(&pages) {
            let sentence = format!("Choose from 1 to {} pages.", most::PAGES);
            return Err(Refused::new(sentence));
        }
        let budget = Budget::new(&self.reader, limits);
        let first = Page::open(start, &budget).await?;
        first.require_html()?;
        let (url, final_url) = (first.asked.to_string(), first.url.to_string());
        let site = site_of(&first.url);
        let mut walk = Walk::new(&budget, site, breadth, links);
        let pages_limited = walk.read_pages(first, pages).await;
        walk.ask_links().await;
        Ok(BrokenLinks {
            url,
            final_url,
            scope: breadth,
            summary: walk.summary(),
            links: walk.checked_links(),
            pages: walk.pages,
            limits: LinkLimits {
                links,
                pages,
                pages_limited,
            },
            notes: walk.notes,
        })
    }
}

/// A link, where it was found and what became of it.
struct Found {
    url: Url,
    text: String,
    on: Vec<String>,
    checked: Option<Checked>,
}

/// The walk over the pages and their links.
struct Walk<'a> {
    budget: &'a Budget<'a>,
    site: String,
    breadth: Breadth,
    most_links: usize,
    pages: Vec<PageRead>,
    links: Vec<Found>,
    /// The place of each link in the list.
    places: HashMap<Url, usize>,
    /// The pages that were read. A link to one of them is not asked again.
    read: HashMap<Url, Checked>,
    skipped: usize,
    notes: Vec<String>,
}

impl<'a> Walk<'a> {
    fn new(budget: &'a Budget<'a>, site: String, breadth: Breadth, most_links: usize) -> Self {
        Self {
            budget,
            site,
            breadth,
            most_links,
            pages: Vec::new(),
            links: Vec::new(),
            places: HashMap::new(),
            read: HashMap::new(),
            skipped: 0,
            notes: Vec::new(),
        }
    }

    fn note(&mut self, note: String) {
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }

    /// Reads up to so many pages of the site and collects their links. The answer: whether the site has more.
    async fn read_pages(&mut self, first: Page, most: usize) -> bool {
        let mut site = Site::new(self.site.clone(), self.budget);
        let mut known = HashSet::from([first.url.clone()]);
        let mut waiting = VecDeque::from([first.url.clone()]);
        let mut first = Some(first);
        while self.pages.len() < most {
            let Some(url) = waiting.pop_front() else {
                return false;
            };
            let page = match first.take() {
                Some(first) => Ok(first),
                None => Page::of_site(&url, &mut site).await,
            };
            let taken = page.and_then(|page| self.take(&url, &page));
            match taken {
                Ok(()) => {}
                Err(Failure::Limit(limit)) => {
                    self.note(limit.to_owned());
                    return false;
                }
                Err(failure) => self.not_read(&url, &failure),
            }
            if self.breadth == Breadth::Page {
                return false;
            }
            for link in &self.links {
                let is_page = is_on(&link.url, &self.site) && !is_file(&link.url);
                if is_page && known.insert(link.url.clone()) {
                    waiting.push_back(link.url.clone());
                }
            }
        }
        !waiting.is_empty()
    }

    fn not_read(&mut self, url: &Url, failure: &Failure) {
        let reason = match failure {
            Failure::OtherSite(target) => format!(
                "It redirects to another site, {}, so its links were not read.",
                host_of(target)
            ),
            failure => failure.sentence().into_owned(),
        };
        self.pages.push(PageRead {
            url: url.to_string(),
            status: None,
            links: 0,
            reason: Some(reason),
        });
    }

    /// Takes the links of a page. The page itself counts as a link that was asked.
    fn take(&mut self, url: &Url, page: &Page) -> Result<(), Failure> {
        let status = page.answer.status;
        let redirects = u32::from(page.url != *url);
        self.read
            .insert(url.clone(), Checked::answered(&page.url, status, redirects));
        let is_page = page.answer.is_html() && page.answer.is_success();
        let links = if is_page { self.collect(page)? } else { 0 };
        let shown = if is_page { &page.url } else { url };
        self.pages.push(PageRead {
            url: shown.to_string(),
            status: Some(status),
            links,
            reason: None,
        });
        Ok(())
    }

    /// How many links of a page are new.
    fn collect(&mut self, page: &Page) -> Result<usize, Failure> {
        let before = self.links.len();
        let tree = self.budget.tree(&page.answer.text())?;
        let base = tree.base(&page.url);
        for element in tree.named(&["a", "area"]) {
            if element.attr("href").is_none() {
                continue;
            }
            let href = attribute(element.value(), "href");
            let is_link = !href.is_empty() && !href.starts_with('#') && !is_other_kind(href);
            let Some(url) = resolved(href, &base).filter(|_| is_link) else {
                self.skipped += 1;
                continue;
            };
            if let Some(place) = self.places.get(&url) {
                let on = &mut self.links[*place].on;
                if !on.iter().any(|known| known == page.url.as_str()) {
                    on.push(page.url.to_string());
                }
                continue;
            }
            if self.links.len() >= self.most_links {
                let most = self.most_links;
                self.note(format!(
                    "Only the first {most} distinct links were checked."
                ));
                continue;
            }
            self.places.insert(url.clone(), self.links.len());
            self.links.push(Found {
                url,
                text: text_of(element, LONGEST_TEXT),
                on: vec![page.url.to_string()],
                checked: None,
            });
        }
        Ok(self.links.len() - before)
    }

    /// Asks every link that was not read as a page.
    async fn ask_links(&mut self) {
        let asker = Asker {
            budget: self.budget,
            site: &self.site,
            asked: Mutex::default(),
        };
        for link in &mut self.links {
            link.checked = self.read.get(&link.url).cloned();
        }
        let open = self.links.iter_mut().filter(|link| link.checked.is_none());
        let open = Mutex::new(open);
        let next = || open.lock().unwrap_or_else(PoisonError::into_inner).next();
        // Who has an answer takes the next link at once, before anybody else has a turn.
        let askers = (0..AT_ONCE).map(|_| async {
            while let Some(link) = next() {
                link.checked = Some(asker.check(&link.url).await);
            }
        });
        join_all(askers).await;
        let reasons = |is_enough: bool| {
            self.links.iter().any(|link| {
                let checked = link.checked.as_ref();
                checked.is_some_and(|checked| {
                    let was_enough = checked.reason.as_deref() == Some(ENOUGH_ASKED);
                    checked.outcome == Outcome::NotChecked && was_enough == is_enough
                })
            })
        };
        let (stopped, enough) = (reasons(false), reasons(true));
        if stopped {
            self.note(STOPPED_NOTE.to_owned());
        }
        if enough {
            self.note(ENOUGH_ASKED_NOTE.to_owned());
        }
    }

    fn summary(&self) -> Summary {
        let count = |outcome| {
            let checked = self.links.iter().filter_map(|link| link.checked.as_ref());
            checked.filter(|checked| checked.outcome == outcome).count()
        };
        Summary {
            total: self.links.len(),
            ok: count(Outcome::Ok),
            redirected: count(Outcome::Redirected),
            broken: count(Outcome::Broken),
            blocked: count(Outcome::Blocked),
            errors: count(Outcome::Error),
            not_checked: count(Outcome::NotChecked),
            skipped: self.skipped,
        }
    }

    fn checked_links(&mut self) -> Vec<CheckedLink> {
        let links = std::mem::take(&mut self.links).into_iter();
        let links = links.filter_map(|link| {
            let Checked {
                status,
                final_url,
                redirects,
                outcome,
                reason,
            } = link.checked?;
            Some(CheckedLink {
                internal: is_on(&link.url, &self.site),
                url: link.url.into(),
                status,
                final_url,
                redirects,
                outcome,
                reason,
                text: link.text,
                found_on: link.on.into_iter().take(FOUND_ON).collect(),
            })
        });
        links.collect()
    }
}

impl Checked {
    /// What an answer means for a link.
    fn answered(url: &Url, status: u16, redirects: u32) -> Self {
        let (outcome, reason) = match status {
            200..=299 if redirects > 0 => (Outcome::Redirected, None),
            200..=299 => (Outcome::Ok, None),
            401 | 403 | 429 | 999 => {
                let reason = format!(
                    "The site refused an automated check (HTTP {status}). Open the link in a browser to confirm."
                );
                (Outcome::Blocked, Some(reason))
            }
            300..=399 => {
                let reason = "The redirect has no destination.".to_owned();
                (Outcome::Error, Some(reason))
            }
            _ => (Outcome::Broken, Some(format!("HTTP {status}"))),
        };
        Self {
            status: Some(status),
            final_url: Some(url.to_string()),
            redirects,
            outcome,
            reason,
        }
    }

    fn unanswered(redirects: u32, outcome: Outcome, reason: String) -> Self {
        Self {
            status: None,
            final_url: None,
            redirects,
            outcome,
            reason: Some(reason),
        }
    }
}

/// Asks links for their status, without asking the robots file of their site.
struct Asker<'a> {
    budget: &'a Budget<'a>,
    site: &'a str,
    /// How many requests each other site got.
    asked: Mutex<HashMap<String, u32>>,
}

impl Asker<'_> {
    async fn check(&self, link: &Url) -> Checked {
        let mut url = link.clone();
        let mut redirects = 0;
        while redirects <= REDIRECTS {
            if !self.may_ask(&url) {
                let reason = ENOUGH_ASKED.to_owned();
                return Checked::unanswered(redirects, Outcome::NotChecked, reason);
            }
            let next = match self.budget.ask(&url, &site_of(&url), LINK).await {
                Ok(answer) => match answer.location().filter(|_| answer.is_redirect()) {
                    Some(place) => led_to(&place, &url),
                    None => return Checked::answered(&url, answer.status, redirects),
                },
                Err(failure) => Err(failure),
            };
            url = match next {
                Ok(next) => next,
                Err(failure) => {
                    let outcome = match failure {
                        Failure::Limit(_) => Outcome::NotChecked,
                        _ => Outcome::Error,
                    };
                    let reason = failure.sentence().into_owned();
                    return Checked::unanswered(redirects, outcome, reason);
                }
            };
            redirects += 1;
        }
        let reason = format!("The link redirects more than {REDIRECTS} times.");
        Checked {
            final_url: Some(url.to_string()),
            ..Checked::unanswered(redirects, Outcome::Error, reason)
        }
    }

    fn may_ask(&self, url: &Url) -> bool {
        if is_on(url, self.site) {
            return true;
        }
        let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        let count = asked.entry(host).or_default();
        if *count >= TO_ANOTHER_SITE {
            return false;
        }
        *count += 1;
        true
    }
}

/// The host with its port, as a person knows it.
fn host_of(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    url.port()
        .map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"))
}

/// Whether a link names something that is no page, such as a mail address.
fn is_other_kind(href: &str) -> bool {
    const KINDS: [&str; 8] = [
        "mailto",
        "tel",
        "sms",
        "javascript",
        "data",
        "ftp",
        "file",
        "blob",
    ];
    let scheme = href.split_once(':').map(|(scheme, _)| scheme);
    scheme.is_some_and(|name| KINDS.iter().any(|kind| name.eq_ignore_ascii_case(kind)))
}

/// Whether an address ends like a file that is no page.
fn is_file(url: &Url) -> bool {
    const ENDINGS: [&str; 22] = [
        "pdf", "jpg", "jpeg", "png", "gif", "webp", "svg", "zip", "gz", "mp4", "mp3", "webm",
        "doc", "docx", "xls", "xlsx", "ppt", "pptx", "csv", "json", "xml", "txt",
    ];
    let ending = url.path().rsplit_once('.').map(|(_, ending)| ending);
    ending.is_some_and(|ending| {
        ENDINGS
            .iter()
            .any(|known| ending.eq_ignore_ascii_case(known))
    })
}
