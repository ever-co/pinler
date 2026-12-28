// SPDX-License-Identifier: Apache-2.0
//! The authors a page names to its reader.

use ever_pinler_text_rules::characters::is_space;
use url::Url;

use super::found::Found;
use crate::page::{NodeId, Page, nothing};

/// The author a page names in its head, in a link and in a block of its own.
pub(super) fn bylines(page: &Page, found: &mut Found<'_>, address: &Url) {
    for meta in page.named("meta", nothing) {
        if names_author(page, meta) {
            found.author(page.attribute(meta, "content").unwrap_or_default());
        }
    }
    for link in page.named("a", nothing) {
        if leads_to_author(page, link) {
            found.author(&page.text(link, nothing));
            if let Some(target) = page.attribute(link, "href") {
                found.author_page(target, address);
            }
        }
    }
    for block in page.elements(Page::ROOT, nothing) {
        if has_property(page, block, "author") {
            found.author(&name_in(page, block));
        }
    }
}

fn names_author(page: &Page, meta: NodeId) -> bool {
    let name = page.attribute(meta, "name");
    name.is_some_and(|name| name.eq_ignore_ascii_case("author"))
}

fn leads_to_author(page: &Page, link: NodeId) -> bool {
    let relations = page.attribute(link, "rel").unwrap_or_default();
    let mut words = relations.split(is_space);
    words.any(|word| word.eq_ignore_ascii_case("author"))
}

fn has_property(page: &Page, node: NodeId, property: &str) -> bool {
    page.attribute(node, "itemprop") == Some(property)
}

/// The name a block marks as one, or all it says.
fn name_in(page: &Page, block: NodeId) -> String {
    let mut inside = page.elements(block, nothing);
    let Some(name) = inside.find(|node| has_property(page, *node, "name")) else {
        return page.text(block, nothing);
    };
    match page.attribute(name, "content") {
        Some(content) => content.to_owned(),
        None => page.text(name, nothing),
    }
}
