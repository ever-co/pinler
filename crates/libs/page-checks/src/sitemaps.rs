// SPDX-License-Identifier: Apache-2.0
//! The addresses a site lists in its sitemaps.

use ever_pinler_crawler::sitemap::ListKind;
use ever_pinler_page_reader::address::site_of;
use ever_pinler_page_reader::sitemaps::{Found, Limits as Search, Outcome, Source, discover, note};
use ever_pinler_page_reader::{Budget, Site};
use serde::Serialize;
use url::Url;

use crate::{Checks, Refused, limits, most};

/// How far a search goes.
const SEARCH: Search = Search {
    documents: 25,
    index_depth: 2,
    entries: most::SITEMAP_URLS,
    declarations: 100,
    bytes: 10_000_000,
};

/// Where the sitemaps of a site were found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum SitemapSource {
    /// The address is one.
    #[serde(rename = "configured")]
    Given,
    /// The robots file names them.
    #[serde(rename = "robots.txt")]
    RobotsFile,
    /// At the usual address.
    #[serde(rename = "conventional")]
    UsualAddress,
}

impl From<Source> for SitemapSource {
    fn from(source: Source) -> Self {
        match source {
            Source::Given => Self::Given,
            Source::RobotsFile => Self::RobotsFile,
            Source::UsualAddress => Self::UsualAddress,
        }
    }
}

/// A file the check asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SitemapRead {
    /// Its address.
    pub url: String,
    /// `urlset`, `sitemapindex`, `Already read` or `Unavailable`.
    pub result: &'static str,
    /// How many entries it has. A file of more than 50,000, the most the standard allows, has that many here.
    pub entries: Option<usize>,
    /// Why it was not read.
    pub reason: Option<String>,
}

/// The addresses a site lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SitemapUrls {
    /// The address that was asked for.
    pub url: String,
    /// Where the sitemaps were found.
    pub source: SitemapSource,
    /// The files, in the order they were read.
    pub sitemaps: Vec<SitemapRead>,
    /// The addresses of pages, each once.
    pub urls: Vec<String>,
    /// How many they are.
    pub total: usize,
    /// Whether there are more.
    pub limited: bool,
    /// How many entries name no address of this site.
    pub skipped_locations: usize,
    /// What a person should know about the list.
    pub notes: Vec<&'static str>,
}

impl Checks {
    /// Lists the addresses in a sitemap, or in the sitemaps of a site.
    ///
    /// # Errors
    ///
    /// No sitemap could be read. The sentence says why the first one was not.
    pub async fn sitemap_urls(&self, target: &Url) -> Result<SitemapUrls, Refused> {
        let budget = Budget::new(&self.reader, limits::SITEMAPS);
        let mut site = Site::new(site_of(target), &budget);
        let given = looks_like_sitemap(target).then_some(target);
        report(target, discover(&mut site, target, given, SEARCH).await)
    }
}

fn report(target: &Url, found: Found) -> Result<SitemapUrls, Refused> {
    let files = found.files.iter().map(|file| {
        let (result, entries, reason) = match &file.outcome {
            Outcome::Listed { kind, entries, .. } => (word(*kind), Some(*entries), None),
            Outcome::AlreadyRead => ("Already read", None, None),
            Outcome::Unavailable(failure) => {
                let reason = failure.in_a_crawl().into_owned();
                ("Unavailable", None, Some(reason))
            }
        };
        SitemapRead {
            url: file.url.to_string(),
            result,
            entries,
            reason,
        }
    });
    let files: Vec<SitemapRead> = files.collect();
    if found.read == 0 {
        let reason = files.into_iter().find_map(|file| file.reason);
        let sentence = reason.map_or_else(
            || "No sitemap could be read. Enter the sitemap address directly.".to_owned(),
            |reason| format!("No sitemap could be read: {reason}"),
        );
        return Err(Refused::new(sentence));
    }
    let limits = [note::MANY_ENTRIES, note::MANY_DOCUMENTS];
    Ok(SitemapUrls {
        url: target.to_string(),
        source: found.source.into(),
        sitemaps: files,
        total: found.pages.len(),
        urls: found
            .pages
            .into_iter()
            .map(|page| page.url.into())
            .collect(),
        limited: limits.iter().any(|limit| found.notes.contains(limit)),
        skipped_locations: found.skipped,
        notes: found.notes,
    })
}

const fn word(kind: ListKind) -> &'static str {
    match kind {
        ListKind::Pages => "urlset",
        ListKind::Lists => "sitemapindex",
    }
}

/// Whether an address is a sitemap itself and not a site that has some.
fn looks_like_sitemap(url: &Url) -> bool {
    let path = url.path().to_ascii_lowercase();
    let ending = path.rsplit_once('.').map(|(_, ending)| ending);
    ending == Some("xml") || path.contains("sitemap")
}
