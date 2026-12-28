// SPDX-License-Identifier: Apache-2.0
//! The way from the engines to the pages of a domain, by the part of the site a page stands in.

use std::collections::BTreeMap;

use uuid::Uuid;

/// The pages named within a part of the site.
const PAGES: usize = 3;

/// How often an engine cites a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Step {
    pub(crate) engine: Uuid,
    /// The page without its scheme and query, as in `example.com/blog/a`.
    pub(crate) key: String,
    pub(crate) url: String,
    pub(crate) title: Option<String>,
    pub(crate) citations: i64,
}

/// A page within its part of the site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Page {
    pub(crate) url: String,
    pub(crate) title: Option<String>,
    pub(crate) citations: i64,
}

/// A part of the site: the first step of the path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Section {
    /// `/` for the front page and the pages right below it.
    pub(crate) name: String,
    pub(crate) citations: i64,
    pub(crate) by_engine: BTreeMap<Uuid, i64>,
    /// How many pages of it are cited, and the most cited of them.
    pub(crate) all_pages: usize,
    pub(crate) pages: Vec<Page>,
}

/// The part of the site a page stands in: `/blog` for `example.com/blog/a`, `/` for a page right below the front page.
fn section(key: &str) -> String {
    let mut parts = key.split('/').skip(1).filter(|part| !part.is_empty());
    match (parts.next(), parts.next()) {
        (Some(first), Some(_)) => format!("/{first}"),
        _ => "/".to_owned(),
    }
}

/// The parts of the site the engines read, the most cited first.
pub(crate) fn sections(steps: Vec<Step>) -> Vec<Section> {
    let mut found: BTreeMap<String, (Section, BTreeMap<String, Page>)> = BTreeMap::new();
    for step in steps {
        let name = section(&step.key);
        let (row, pages) = found.entry(name).or_default();
        row.citations += step.citations;
        *row.by_engine.entry(step.engine).or_default() += step.citations;
        let page = pages.entry(step.key).or_insert(Page {
            url: step.url,
            title: None,
            citations: 0,
        });
        page.citations += step.citations;
        page.title = page.title.take().or(step.title);
    }
    let rows = found.into_iter().map(|(name, (row, pages))| {
        let mut pages: Vec<Page> = pages.into_values().collect();
        pages.sort_by_key(|page| std::cmp::Reverse(page.citations));
        let all_pages = pages.len();
        pages.truncate(PAGES);
        Section {
            name,
            all_pages,
            pages,
            ..row
        }
    });
    let mut rows: Vec<Section> = rows.collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.citations));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_of_the_site_adds_up_over_engines_and_names_its_most_cited_pages() {
        let step = |engine: u128, key: &str, citations| Step {
            engine: Uuid::from_u128(engine),
            key: key.to_owned(),
            url: format!("https://{key}"),
            title: None,
            citations,
        };
        let rows = sections(vec![
            step(1, "example.com/blog/a", 5),
            step(2, "example.com/blog/a", 2),
            step(1, "example.com/blog/b", 6),
            step(1, "example.com/blog/c", 1),
            step(1, "example.com/blog/d", 2),
            step(2, "example.com", 3),
            step(2, "example.com/about", 1),
        ]);
        let named: Vec<_> = rows
            .iter()
            .map(|row| (row.name.as_str(), row.citations))
            .collect();
        assert_eq!(named, [("/blog", 16), ("/", 4)]);
        let blog = &rows[0];
        assert_eq!(blog.by_engine[&Uuid::from_u128(1)], 14);
        assert_eq!(blog.by_engine[&Uuid::from_u128(2)], 2);
        assert_eq!(blog.all_pages, 4);
        let pages: Vec<_> = blog.pages.iter().map(|page| page.citations).collect();
        assert_eq!(pages, [7, 6, 2]);
    }
}
