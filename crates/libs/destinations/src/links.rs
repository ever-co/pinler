// SPDX-License-Identifier: Apache-2.0
//! The other lists a list links to. Pinler reads the list's file to prepare an entry anyway, so finding them costs no
//! request of its own.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::{Regex, RegexBuilder};

/// A link to a repository on GitHub, up to the end of its name. What may follow the name is checked apart.
static REPOSITORY_LINK: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let pattern =
        r"https://(?:www\.)?github\.com/([A-Za-z0-9][A-Za-z0-9-]{0,38})/([A-Za-z0-9._-]{1,100})";
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .ok()
});

/// The most lists one file gives.
const MOST_LISTS: usize = 100;

/// The badge nearly every list carries links to the index of lists, which takes lists, never products.
const BADGE_TARGET: &str = "sindresorhus/awesome";

/// What may follow a link to a repository's front page.
fn ends_a_link(rest: &str) -> bool {
    rest.chars()
        .next()
        .is_none_or(|next| next.is_whitespace() || ")]>\"'#,".contains(next))
}

/// The name of the repository a link points at: only an optional `.git`, slash or fragment may follow the name.
fn front_page(name: &str, rest: &str) -> Option<String> {
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    if !ends_a_link(rest) {
        return None;
    }
    let suffix = name.len().checked_sub(".git".len()).filter(|&at| at > 0);
    let cut = suffix.filter(|&at| {
        name.get(at..)
            .is_some_and(|end| end.eq_ignore_ascii_case(".git"))
    });
    let bare = cut.and_then(|at| name.get(..at)).unwrap_or(name);
    Some(bare.to_owned())
}

/// Curated lists name themselves "awesome-..." almost without exception, so the name marks a linked repository as a
/// list.
fn named_like_a_list(name: &str) -> bool {
    name.to_lowercase().contains("awesome")
}

/// The lists a list's file links to, in the order they appear, once each, without the list itself and the badge index.
#[must_use]
pub fn linked_lists(content: &str, own: &str) -> Vec<String> {
    let Some(link) = REPOSITORY_LINK.as_ref() else {
        return Vec::new();
    };
    let own = own.to_lowercase();
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for captured in link.captures_iter(content) {
        let (Some(whole), Some(owner), Some(name)) =
            (captured.get(0), captured.get(1), captured.get(2))
        else {
            continue;
        };
        let rest = &content[whole.end()..];
        let Some(name) = front_page(name.as_str(), rest) else {
            continue;
        };
        let full_name = format!("{}/{name}", owner.as_str());
        let key = full_name.to_lowercase();
        let is_itself = key == own;
        let is_badge = key == BADGE_TARGET;
        if !named_like_a_list(&name) || is_itself || is_badge || !seen.insert(key) {
            continue;
        }
        found.push(full_name);
        if found.len() == MOST_LISTS {
            break;
        }
    }
    found
}
