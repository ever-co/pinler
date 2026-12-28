// SPDX-License-Identifier: Apache-2.0
//! The rows of an audit that say what was read and what was left out: one for each sitemap, one for the search in the
//! sitemaps, one for the pages, and one for the page rules that could not run.

use ever_pinler_core::contract::CallError;
use ever_pinler_core::name::PartId;
use ever_pinler_crawler::sitemap::ListKind;
use ever_pinler_page_reader::sitemaps::{FileRead, Found, Limits, NamedBy, Outcome};
use ever_pinler_research_provider_api::{Observation, Observed};
use serde::Serialize;
use serde_json::{Map, Value, json};
use url::Url;

use crate::page::{counted, said};

/// What an observation keeps beside its value.
pub(crate) type Details = Map<String, Value>;

/// Details from their names and values. What is null is left out.
pub(crate) fn details<const N: usize>(pairs: [(&str, Value); N]) -> Details {
    let known = pairs.into_iter().filter(|(_, value)| !value.is_null());
    known
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

/// One page an audit went to.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Attempt {
    /// The address it was found under.
    pub requested_url: String,
    /// Who named it: `start`, `sitemap` or `link`.
    pub source: &'static str,
    /// The sitemap or the page that names it.
    pub from: String,
    /// What came of it.
    pub outcome: String,
    /// The address that answered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub final_url: Option<String>,
}

impl Attempt {
    pub(crate) const INSPECTED: &'static str = "inspected";
    pub(crate) const INSPECTED_BEFORE: &'static str = "already inspected";
    pub(crate) const NOT_HTML: &'static str = "non-HTML";
    pub(crate) const UNAVAILABLE: &'static str = "unavailable";
    pub(crate) const LIMIT: &'static str = "collection limit";

    /// Whether the page was read as one.
    pub(crate) fn was_inspected(&self) -> bool {
        [Self::INSPECTED, Self::INSPECTED_BEFORE].contains(&self.outcome.as_str())
    }
}

fn row(
    kind: &str,
    label: &str,
    url: &Url,
    value: Option<Observed>,
    details: Details,
) -> Observation {
    Observation {
        kind: kind.to_owned(),
        label: label.to_owned(),
        value,
        url: Some(url.to_string()),
        details: Some(details),
    }
}

/// The row of one sitemap.
pub(crate) fn of_a_sitemap(file: &FileRead) -> Observation {
    let source = match &file.named_by {
        NamedBy::Start(source) => source.word(),
        NamedBy::Index(url) => url.as_str(),
    };
    let answered = file.answered.as_ref();
    let mut told = details([
        ("source", source.into()),
        ("depth", file.depth.into()),
        ("finalUrl", answered.map(|(url, _)| url.as_str()).into()),
        ("httpStatus", answered.map(|(_, status)| *status).into()),
    ]);
    let value = match &file.outcome {
        Outcome::Listed {
            kind,
            entries,
            considered,
        } => {
            told.insert("entriesFound".to_owned(), (*entries).into());
            told.insert("entriesConsidered".to_owned(), (*considered).into());
            match kind {
                ListKind::Pages => "urlset",
                ListKind::Lists => "sitemapindex",
            }
        }
        Outcome::AlreadyRead => "Already read",
        Outcome::Unavailable(failure) => {
            told.insert("reason".to_owned(), failure.in_a_crawl().into());
            "Unavailable"
        }
    };
    row(
        "sitemap-document",
        "Sitemap document",
        &file.url,
        said(value),
        told,
    )
}

/// The row of a search in the sitemaps, of one a person named or of those the site names.
pub(crate) fn of_the_search(
    start: &Url,
    named: Option<&Url>,
    limits: &Limits,
    found: &Found,
) -> Observation {
    let value = if found.read == 0 {
        "unavailable"
    } else if found.notes.is_empty() {
        "complete"
    } else {
        "partial"
    };
    let pages = found.pages.iter();
    let pages =
        pages.map(|page| json!({ "url": page.url.as_str(), "sitemapUrl": page.list.as_str() }));
    let told = details([
        ("source", found.source.word().into()),
        ("configuredUrl", named.map(Url::as_str).into()),
        ("robotsDeclarations", found.declared.into()),
        ("startingUrl", start.as_str().into()),
        (
            "limits",
            json!({
                "documents": limits.documents,
                "indexDepth": limits.index_depth,
                "entries": limits.entries,
                "robotsDeclarations": limits.declarations,
                "responseBytes": limits.bytes,
            }),
        ),
        ("documentsRead", found.read.into()),
        ("entriesConsidered", found.considered.into()),
        ("skippedLocations", found.skipped.into()),
        ("discoveredPages", pages.collect()),
        ("reasons", found.notes.clone().into()),
    ]);
    row(
        "sitemap-coverage",
        "Sitemap discovery coverage",
        start,
        said(value),
        told,
    )
}

/// A plugin whose page rules are missing from the findings of an audit.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Missing {
    plugin: PartId,
    /// The code of what went wrong, for who mends it. The text of an error is for a log and does not stand here.
    reason: String,
    /// On how many pages it failed. None: it ran on none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pages: Option<usize>,
}

impl Missing {
    /// One that could not be asked at all.
    pub(crate) fn everywhere(plugin: &PartId, why: &CallError) -> Self {
        Self {
            plugin: plugin.clone(),
            reason: why.code.clone().into_owned(),
            pages: None,
        }
    }

    /// Counts a page on which a plugin failed. Its first reason stays.
    pub(crate) fn on_a_page(missing: &mut Vec<Self>, plugin: &PartId, why: &CallError) {
        let known = missing.iter_mut().find(|one| one.plugin == *plugin);
        if let Some(known) = known {
            known.pages = known.pages.map(|pages| pages + 1);
            return;
        }
        let first = Self::everywhere(plugin, why);
        missing.push(Self {
            pages: Some(1),
            ..first
        });
    }
}

/// The plugins whose page rules an audit went on without. There is no such row when all of them ran.
pub(crate) fn of_missing_rules(start: &Url, missing: &[Missing]) -> Observation {
    let reason = "Some checks could not run, so what they look for is missing from these findings.";
    row(
        "rule-coverage",
        "Page checks that did not run",
        start,
        Some(counted(missing.len())),
        details([("reasons", json!([reason])), ("plugins", json!(missing))]),
    )
}

/// The last row about the site: how many pages were read, and why no more.
pub(crate) fn of_the_pages(start: &Url, inspected: usize, told: Details) -> Observation {
    let value = Some(counted(inspected));
    row(
        "audit-coverage",
        "Discovered pages inspected",
        start,
        value,
        told,
    )
}
