// SPDX-License-Identifier: Apache-2.0
//! What one page shows, in the order a person reads it, and what to do about it.

use std::collections::HashSet;
use std::hash::{BuildHasher as _, RandomState};

use ever_pinler_page_reader::address::{LONGEST, is_on};
use ever_pinler_page_reader::html::{ElementRef, Tree, full_text, own_text, resolved};
use ever_pinler_page_rule_api::PageMethod;
use ever_pinler_research_provider_api::{
    Observation, Observed, Priority, Recommendation, RunResult,
};
use ever_pinler_text_rules::characters::trim;
use serde::de::IgnoredAny;
use serde_json::{Number, Value};
use url::Url;

use crate::coverage::details;

/// What is told about a page nobody can read into a tree.
pub(crate) const UNREADABLE: &str = "The page is too large or too deeply nested to read.";

/// The findings of one page.
pub(crate) struct Sheet {
    url: String,
    method: PageMethod,
    pub(crate) result: RunResult,
}

/// A text, or nothing for an empty one.
pub(crate) fn said(text: impl Into<String>) -> Option<Observed> {
    let text = text.into();
    (!text.is_empty()).then_some(Observed::Text(text))
}

pub(crate) fn counted(count: usize) -> Observed {
    Observed::Number(Number::from(count))
}

impl Sheet {
    pub(crate) fn new(url: &Url, method: PageMethod) -> Self {
        Self {
            url: url.to_string(),
            method,
            result: RunResult::default(),
        }
    }

    /// Notes what the audit saw. The answer is what a recommendation shows it by.
    pub(crate) fn note(&mut self, kind: &str, label: &str, value: Option<Observed>) -> u64 {
        let place = self.result.observations.len() as u64;
        self.result.observations.push(Observation {
            kind: kind.to_owned(),
            label: label.to_owned(),
            value,
            url: Some(self.url.clone()),
            details: Some(details([("method", Value::from(self.method.word()))])),
        });
        place
    }

    pub(crate) fn observe(&mut self, label: &str, value: Option<Observed>) -> u64 {
        self.note("audit", label, value)
    }

    pub(crate) fn advise(
        &mut self,
        priority: Priority,
        title: &str,
        reason: impl Into<String>,
        shows: u64,
    ) {
        self.result.recommendations.push(Recommendation {
            priority: Some(priority),
            title: title.to_owned(),
            reason: reason.into(),
            evidence: vec![shows],
        });
    }

    /// Notes what a page of the site shows. `robots` is its `x-robots-tag`, and `links` counts its own [`Links`].
    fn judge(&mut self, tree: &Tree, robots: Option<String>, links: usize) {
        self.judge_title(tree);
        self.judge_description(tree);
        self.judge_headings(tree);
        self.judge_canonical(tree);
        self.judge_indexing(tree, robots);
        self.judge_structured_data(tree);
        let language = tree.named(&["html"]).next();
        let language = language.and_then(|html| html.attr("lang"));
        self.observe("HTML language", language.and_then(said));
        self.observe("Internal link destinations", Some(counted(links)));
    }

    fn judge_title(&mut self, tree: &Tree) {
        let count = tree.titles().count();
        let first = tree.titles().next().map(full_text);
        let title = first.as_deref().map(trim).and_then(said);
        let is_missing = title.is_none();
        let shown = self.observe("Page title", title);
        if is_missing || count > 1 {
            let reason = format!(
                "The snapshot contains {count} title elements and needs one nonempty title."
            );
            self.advise(
                Priority::Medium,
                "Set one descriptive page title",
                reason,
                shown,
            );
        }
    }

    fn judge_description(&mut self, tree: &Tree) {
        let first = named_metas(tree, &["description"]).next();
        let description = first.and_then(|meta| meta.attr("content"));
        let description = description.map(trim).and_then(said);
        let is_missing = description.is_none();
        let shown = self.observe("Meta description", description);
        if is_missing {
            let reason = "This snapshot has no meta description. Add a concise summary if the page is intended for \
                          search.";
            self.advise(Priority::Medium, "Review the search snippet", reason, shown);
        }
    }

    fn judge_headings(&mut self, tree: &Tree) {
        let count = tree.with_text("h1");
        let shown = self.observe("Primary headings", Some(counted(count)));
        if count == 0 {
            let reason = "The page has no nonempty H1. Check whether its primary topic is clear to a reader.";
            self.advise(
                Priority::Medium,
                "Identify the main topic in a heading",
                reason,
                shown,
            );
        }
    }

    fn judge_canonical(&mut self, tree: &Tree) {
        let declares = |link: &ElementRef<'_>| {
            let mut words = link
                .attr("rel")
                .unwrap_or_default()
                .split_ascii_whitespace();
            words.any(|word| word.eq_ignore_ascii_case("canonical"))
        };
        let links: Vec<ElementRef<'_>> = tree.named(&["link"]).filter(declares).collect();
        let first = links.first().and_then(|link| link.attr("href"));
        let shown = self.observe("Declared canonical", first.and_then(said));
        if links.len() > 1 {
            let reason =
                "The page declares several canonical links. Verify the intended indexed URL.";
            self.advise(
                Priority::High,
                "Resolve multiple canonical declarations",
                reason,
                shown,
            );
        }
    }

    fn judge_indexing(&mut self, tree: &Tree, header: Option<String>) {
        let metas = named_metas(tree, &["robots", "googlebot"]);
        let written = metas.map(|meta| meta.attr("content").unwrap_or_default().to_owned());
        let said_so: Vec<String> = header
            .into_iter()
            .chain(written)
            .filter(|directives| !directives.is_empty())
            .collect();
        let directives = said_so.join(", ");
        let shown = self.observe("Indexing directives", said(directives.as_str()));
        if keeps_out(&directives) {
            let reason = "A noindex or none directive is present. Confirm whether this page should appear in search.";
            self.advise(
                Priority::High,
                "Verify intended index exclusion",
                reason,
                shown,
            );
        }
    }

    fn judge_structured_data(&mut self, tree: &Tree) {
        let is_block = |script: &ElementRef<'_>| {
            let kind = script.attr("type").unwrap_or_default();
            kind.eq_ignore_ascii_case("application/ld+json")
        };
        let blocks = tree.named(&["script"]).filter(is_block).map(own_text);
        let (mut count, mut broken) = (0, 0);
        for block in blocks {
            count += 1;
            broken += usize::from(serde_json::from_str::<IgnoredAny>(&block).is_err());
        }
        self.observe("Structured data blocks", Some(counted(count)));
        if broken > 0 {
            let shown = self.observe("Invalid JSON-LD blocks", Some(counted(broken)));
            let reason = "Some JSON-LD could not be parsed. Validate the markup after the change.";
            self.advise(
                Priority::Medium,
                "Repair invalid structured data",
                reason,
                shown,
            );
        }
    }
}

/// The `meta` elements with one of these names, whatever their case.
fn named_metas<'a>(
    tree: &'a Tree,
    names: &'static [&'static str],
) -> impl Iterator<Item = ElementRef<'a>> {
    tree.named(&["meta"]).filter(|meta| {
        let name = meta.attr("name").unwrap_or_default();
        names.iter().any(|one| name.eq_ignore_ascii_case(one))
    })
}

/// Whether directives for crawlers keep a page out of a search index.
fn keeps_out(directives: &str) -> bool {
    let is_part = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
    let mut words = directives.split(|letter| !is_part(letter));
    words.any(|word| {
        ["noindex", "none"]
            .iter()
            .any(|one| word.eq_ignore_ascii_case(one))
    })
}

/// Where the links of a page may lead an audit.
#[derive(Debug, Clone, Default)]
pub(crate) struct Way {
    /// The host of the project. Every name below it belongs to the site.
    pub(crate) site: String,
    /// The pages it knows already.
    pub(crate) known: HashSet<Url>,
    /// How many others it can go to.
    pub(crate) room: usize,
}

/// The pages of the site a page links to. Each address is kept only while it is looked at, except for the first ones:
/// a page can name a hundred thousand of them, each as long as an address may be.
#[derive(Debug, Default)]
pub(crate) struct Links {
    /// How many there are, each counted once.
    count: usize,
    /// The first ones the audit does not know, as many as it can go to, in the order of the page.
    pub(crate) first: Vec<Url>,
    /// Whether another one is longer than any address that is read.
    pub(crate) has_longer: bool,
    /// Whether there are more than it can go to.
    pub(crate) has_more: bool,
}

impl Links {
    fn of(tree: &Tree, page: &Url, way: &Way) -> Self {
        let base = tree.base(page);
        let hasher = RandomState::new();
        let mut seen = HashSet::new();
        let mut links = Self::default();
        let addresses = tree.named(&["a"]).filter_map(|link| link.attr("href"));
        for url in addresses.filter_map(|href| resolved(href, &base)) {
            if !is_on(&url, &way.site) || !seen.insert(hasher.hash_one(&url)) {
                continue;
            }
            links.count += 1;
            if way.known.contains(&url) {
                continue;
            }
            if url.as_str().len() > LONGEST {
                links.has_longer = true;
            } else if links.first.len() < way.room {
                links.first.push(url);
            } else {
                links.has_more = true;
            }
        }
        links
    }
}

/// What a page shows by itself, and where its links lead. None: it cannot be read into a tree. `robots` is its
/// `x-robots-tag`.
pub(crate) async fn judge(
    html: String,
    mut sheet: Sheet,
    page: Url,
    robots: Option<String>,
    way: Way,
) -> Option<(RunResult, Links)> {
    Tree::read_for(html, move |tree| {
        let links = Links::of(tree, &page, &way);
        sheet.judge(tree, robots, links.count);
        (sheet.result, links)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_inside_another_keeps_no_page_out() {
        for directives in [
            "noindex",
            "NoIndex, follow",
            "googlebot: none",
            "max-snippet:-1;none",
        ] {
            assert!(keeps_out(directives), "{directives}");
        }
        for directives in ["", "index, follow", "nonexistent", "noindexed", "no_none"] {
            assert!(!keeps_out(directives), "{directives}");
        }
    }
}
