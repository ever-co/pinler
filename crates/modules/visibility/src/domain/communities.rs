// SPDX-License-Identifier: Apache-2.0
//! The communities of forum sites and their threads, read from the addresses of the pages.

use std::collections::BTreeMap;

/// The threads named within a community.
const THREADS: usize = 5;

/// First steps that stand before the name of a community, as in `/forum/salons`.
const BEFORE_A_NAME: [&str; 12] = [
    "board",
    "boards",
    "c",
    "categories",
    "category",
    "communities",
    "community",
    "f",
    "forum",
    "forums",
    "group",
    "groups",
];

/// First steps that stand before a thread, as in `/threads/which-software.12`.
const BEFORE_A_THREAD: [&str; 9] = [
    "discussion",
    "discussions",
    "question",
    "questions",
    "t",
    "thread",
    "threads",
    "topic",
    "topics",
];

/// Pages of old forums whose query names the thread, as in `/viewtopic.php?t=12`.
const THREAD_PAGES: [&str; 2] = ["showthread.php", "viewtopic.php"];

/// The addresses that only a forum has, whatever the site is called: PostgreSQL reads this against the key of a page.
pub(crate) const SURELY: &str = concat!(
    r"^[^/]+/(r/[^/?]+|forums?/[^/?]+/[^/?]+|threads/[^/?]+|questions/[0-9]+|t/[^/?]+/[0-9]+",
    r"|showthread\.php|viewtopic\.php)"
);

/// Where a page of a forum stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    /// The community, as in `r/salons`; none when the address does not name one.
    pub(crate) community: Option<String>,
    /// It is a thread, and not a list of them.
    pub(crate) thread: bool,
}

/// Reads the place of a page from its key, as in `forum.example.com/c/salons/12`.
pub(crate) fn place(key: &str) -> Place {
    let (address, query) = key.split_once('?').unwrap_or((key, ""));
    let mut steps = address
        .split('/')
        .skip(1)
        .filter(|step| !step.is_empty())
        .map(str::to_lowercase);
    let first = steps.next().unwrap_or_default();
    let second = steps.next();
    let third = steps.next();
    let none = Place {
        community: None,
        thread: false,
    };
    let Some(second) = second else {
        return Place {
            thread: THREAD_PAGES.contains(&first.as_str()) && !query.is_empty(),
            ..none
        };
    };
    if first == "r" {
        return Place {
            community: Some(format!("r/{second}")),
            thread: third.as_deref() == Some("comments"),
        };
    }
    if BEFORE_A_NAME.contains(&first.as_str()) {
        // One more level of the list has no number in it, a thread nearly always has. After `/c/` it is the list's own.
        let numbered = |step: &String| step.chars().any(|one| one.is_ascii_digit());
        return Place {
            community: Some(second),
            thread: first != "c" && third.as_ref().is_some_and(numbered),
        };
    }
    Place {
        thread: BEFORE_A_THREAD.contains(&first.as_str()),
        ..none
    }
}

/// A cited page of a forum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ForumPage {
    pub(crate) site: String,
    /// The page without its scheme, as in `forum.example.com/t/which-software/12`.
    pub(crate) key: String,
    pub(crate) url: String,
    pub(crate) title: Option<String>,
    pub(crate) citations: i64,
    pub(crate) prompts: i64,
}

/// A community and its cited threads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Community {
    pub(crate) site: String,
    /// None for the pages of the site whose address names no community.
    pub(crate) name: Option<String>,
    pub(crate) citations: i64,
    /// How many threads of it are cited, and the most cited of them.
    pub(crate) all_threads: usize,
    pub(crate) threads: Vec<ForumPage>,
}

/// The communities these pages stand in, the most cited first. The pages come the most cited first too.
pub(crate) fn communities(pages: Vec<ForumPage>) -> Vec<Community> {
    let mut found: BTreeMap<(String, Option<String>), Community> = BTreeMap::new();
    for page in pages {
        let place = place(&page.key);
        let row = found
            .entry((page.site.clone(), place.community.clone()))
            .or_insert_with(|| Community {
                site: page.site.clone(),
                name: place.community,
                ..Community::default()
            });
        row.citations += page.citations;
        if place.thread {
            row.all_threads += 1;
            if row.threads.len() < THREADS {
                row.threads.push(page);
            }
        }
    }
    let mut rows: Vec<Community> = found.into_values().collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.citations));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_says_its_community_and_whether_it_is_a_thread() {
        let cases = [
            (
                "talk.example.com/r/Salons/comments/1ab/which_one/",
                Some("r/salons"),
                true,
            ),
            ("talk.example.com/r/salons/", Some("r/salons"), false),
            ("forum.example.com/c/salons/12", Some("salons"), false),
            ("forum.example.com/t/which-software/12", None, true),
            (
                "example.com/forum/salons/which-software.123",
                Some("salons"),
                true,
            ),
            ("example.com/forum/salons/software", Some("salons"), false),
            ("example.com/forum/salons", Some("salons"), false),
            ("example.com/threads/which-software.12", None, true),
            ("example.com/questions/12/which-software", None, true),
            ("example.com/viewtopic.php?t=12", None, true),
            ("example.com/viewtopic.php", None, false),
            (
                "example.com/groups/salon-owners",
                Some("salon-owners"),
                false,
            ),
            ("example.com", None, false),
            ("example.com/about", None, false),
        ];
        for (key, community, thread) in cases {
            let expected = Place {
                community: community.map(str::to_owned),
                thread,
            };
            assert_eq!(place(key), expected, "{key}");
        }
    }

    #[test]
    fn the_pages_of_a_community_add_up_and_name_its_most_cited_threads() {
        let page = |key: &str, citations| ForumPage {
            site: "talk.example.com".to_owned(),
            key: format!("talk.example.com/{key}"),
            url: format!("https://talk.example.com/{key}"),
            title: None,
            citations,
            prompts: 1,
        };
        let mut pages = vec![
            page("r/salons/comments/1/a", 9),
            page("r/Salons/comments/2/b", 7),
            page("r/barbers/comments/3/c", 5),
            page("about", 4),
            page("r/salons", 3),
        ];
        pages.extend((10..15).map(|at| page(&format!("r/salons/comments/{at}/d"), 1)));
        let rows = communities(pages);
        let told: Vec<_> = rows
            .iter()
            .map(|row| {
                let threads = row.threads.len();
                (row.name.as_deref(), row.citations, row.all_threads, threads)
            })
            .collect();
        assert_eq!(
            told,
            [
                (Some("r/salons"), 24, 7, 5),
                (Some("r/barbers"), 5, 1, 1),
                (None, 4, 0, 0),
            ]
        );
        assert_eq!(rows[0].threads[0].citations, 9);
    }
}
