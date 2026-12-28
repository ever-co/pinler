// SPDX-License-Identifier: Apache-2.0
//! Ideas for links within the site: a page that few pages link to, and pages about the same thing that could.

use std::collections::{BTreeSet, HashMap};

use ever_pinler_audit_rule_api::SiteCheck;
use serde::Serialize;
use url::Url;
use utoipa::ToSchema;

use crate::tables::idea;

/// The fewest links in that a page wants.
const FEW_LINKS: usize = 2;
/// The fewest words two titles share.
const SHARED_WORDS: usize = 2;
/// The most ideas for one page.
const MOST_PER_PAGE: usize = 5;
/// A word in the titles of more pages than this says little about what a page is about, and is left out.
const MOST_PAGES_A_WORD: usize = 200;

/// A link that could help a page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub(crate) struct LinkIdea {
    /// The page that could link.
    pub(crate) from: Url,
    /// The page it could link to, which few pages link to.
    pub(crate) to: Url,
    /// The words their titles share.
    pub(crate) shared: Vec<String>,
}

impl LinkIdea {
    /// The idea a row holds. None: a row that cannot be read.
    pub(crate) fn of_row(row: idea::Model) -> Option<Self> {
        Some(Self {
            from: Url::parse(&row.from_address).ok()?,
            to: Url::parse(&row.to_address).ok()?,
            shared: serde_json::from_value(row.shared).ok()?,
        })
    }
}

fn words(title: &str) -> BTreeSet<String> {
    let lower = title.to_lowercase();
    let pieces = lower.split(|letter: char| !letter.is_alphanumeric());
    pieces
        .filter(|word| word.chars().count() > 3)
        .map(str::to_owned)
        .collect()
}

/// Ideas for every page that may be shown in search results and has fewer than two links in: the pages whose titles
/// share the most words with its title. The words of the titles are indexed once, so the time grows with the pages
/// that share words, not with every pair of pages.
pub(crate) fn link_ideas(site: &SiteCheck) -> Vec<LinkIdea> {
    let pages = &site.pages;
    let mut linked_in = vec![0usize; pages.len()];
    for page in pages {
        for to in &page.links {
            if let Some(count) = linked_in.get_mut(*to as usize) {
                *count += 1;
            }
        }
    }
    let titles: Vec<BTreeSet<String>> = pages
        .iter()
        .map(|page| page.title.as_deref().map_or_else(BTreeSet::new, words))
        .collect();
    let mut by_word: HashMap<&str, Vec<usize>> = HashMap::new();
    for (place, title) in titles.iter().enumerate() {
        if pages[place].is_indexable() {
            for word in title {
                by_word.entry(word.as_str()).or_default().push(place);
            }
        }
    }
    let mut ideas = Vec::new();
    for (to, page) in pages.iter().enumerate() {
        if !page.is_indexable() || linked_in[to] >= FEW_LINKS || titles[to].is_empty() {
            continue;
        }
        let mut shared_by: HashMap<usize, usize> = HashMap::new();
        for word in &titles[to] {
            let sharing = by_word.get(word.as_str()).map_or(&[][..], Vec::as_slice);
            if sharing.len() > MOST_PAGES_A_WORD {
                continue;
            }
            for from in sharing.iter().filter(|from| **from != to) {
                *shared_by.entry(*from).or_default() += 1;
            }
        }
        let target = u32::try_from(to).unwrap_or(u32::MAX);
        let mut near: Vec<(usize, usize)> = shared_by
            .into_iter()
            .filter(|(from, count)| *count >= SHARED_WORDS && !pages[*from].links.contains(&target))
            .collect();
        near.sort_by(|one, other| other.1.cmp(&one.1).then(one.0.cmp(&other.0)));
        for (from, _) in near.into_iter().take(MOST_PER_PAGE) {
            ideas.push(LinkIdea {
                from: pages[from].address.clone(),
                to: page.address.clone(),
                shared: titles[to].intersection(&titles[from]).cloned().collect(),
            });
        }
    }
    ideas
}

#[cfg(test)]
mod tests {
    use ever_pinler_audit_rule_api::testing::sample;

    use super::*;

    #[test]
    fn a_page_with_few_links_gets_links_from_pages_about_the_same() {
        let site = sample::site();
        let ideas = link_ideas(&site);
        let paths: Vec<(&str, &str)> = ideas
            .iter()
            .map(|idea| (idea.from.path(), idea.to.path()))
            .collect();
        assert!(paths.contains(&("/copy", "/boots")), "{paths:?}");
        let idea = ideas
            .iter()
            .find(|idea| idea.from.path() == "/copy")
            .expect("an idea");
        assert_eq!(idea.shared, ["boots", "every", "year"]);
    }

    #[test]
    fn ideas_for_ten_thousand_pages_come_at_once() {
        let mut site = sample::site();
        let first = site.pages[0].clone();
        site.pages = (0..10_000)
            .map(|number| {
                let mut page = first.clone();
                let address = format!("https://example.com/p/{number}");
                page.asked = Url::parse(&address).expect("an address");
                page.address = page.asked.clone();
                page.canonical = None;
                page.links = Vec::new();
                page.title = Some(format!("Shop item {} kind {}", number % 50, number % 7));
                page
            })
            .collect();
        let started = std::time::Instant::now();
        let ideas = link_ideas(&site);
        assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
        assert!(ideas.len() <= 10_000 * MOST_PER_PAGE);
    }
}
