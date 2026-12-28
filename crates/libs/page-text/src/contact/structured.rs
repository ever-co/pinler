// SPDX-License-Identifier: Apache-2.0
//! The authors a page names in the data it holds for machines.

mod data;

use ever_pinler_text_rules::characters::trim;
use url::Url;

use super::found::Found;
use crate::page::{NodeId, Page, nothing};
use data::{Data, Node};

const DATA_TYPE: &str = "application/ld+json";
/// The ends of the names of types that stand for a page or an article.
const PAGE_TYPES: [&str; 4] = ["article", "page", "blogposting", "report"];
const DEEPEST: usize = 6;

/// The authors the structured data gives for the page itself. A block that cannot be read says nothing.
pub(super) fn authors(page: &Page, found: &mut Found<'_>, address: &Url) {
    for script in page.named("script", nothing) {
        if !holds_data(page, script) {
            continue;
        }
        let Some(data) = data::read(&page.text(script, nothing)) else {
            continue;
        };
        let mut reading = Reading { found, address };
        reading.look_at(&data, 0, true);
    }
}

/// When the structured data says that the page was published.
pub(super) fn published(page: &Page) -> Option<String> {
    page.named("script", nothing)
        .filter(|script| holds_data(page, *script))
        .filter_map(|script| data::read(&page.text(script, nothing)))
        .find_map(|data| published_in(&data, 0))
}

fn published_in(data: &Data, depth: usize) -> Option<String> {
    if depth > DEEPEST {
        return None;
    }
    match data {
        Data::List(items) => items.iter().find_map(|item| published_in(item, depth + 1)),
        Data::Node(node) => match node.get("datePublished") {
            Some(Data::Text(written)) if is_page(node) => Some(written.clone()),
            _ => published_in(node.get("@graph")?, depth + 1),
        },
        Data::Text(_) | Data::Null | Data::Other => None,
    }
}

fn holds_data(page: &Page, script: NodeId) -> bool {
    let written = page.attribute(script, "type").unwrap_or_default();
    let kind = written.split(';').next().unwrap_or_default();
    trim(kind).eq_ignore_ascii_case(DATA_TYPE)
}

struct Reading<'r, 'a> {
    found: &'r mut Found<'a>,
    address: &'r Url,
}

impl Reading<'_, '_> {
    /// `is_top` says that this stands at the top of a block or of its graph.
    fn look_at(&mut self, data: &Data, depth: usize, is_top: bool) {
        if depth > DEEPEST {
            return;
        }
        match data {
            Data::List(items) => {
                for item in items {
                    self.look_at(item, depth + 1, is_top);
                }
            }
            Data::Node(node) => self.look_at_node(node, depth, is_top),
            Data::Text(_) | Data::Null | Data::Other => {}
        }
    }

    fn look_at_node(&mut self, node: &Node, depth: usize, is_top: bool) {
        if is_top || is_page(node) {
            self.take_authors(node);
        }
        for (name, child) in node.members() {
            let is_author = matches!(name.as_str(), "author" | "creator");
            if !is_author {
                self.look_at(child, depth + 1, name == "@graph");
            }
        }
    }

    /// An author is a name, a node with a name and an address, or a list of either.
    fn take_authors(&mut self, node: &Node) {
        match node.get("author").or_else(|| node.get("creator")) {
            Some(Data::List(authors)) => {
                for author in authors {
                    self.take_author(author);
                }
            }
            Some(author) => self.take_author(author),
            None => {}
        }
    }

    fn take_author(&mut self, author: &Data) {
        match author {
            Data::Text(name) => self.found.author(name),
            Data::Node(person) => {
                if let Some(Data::Text(name)) = person.get("name") {
                    self.found.author(name);
                }
                if let Some(Data::Text(page)) = person.get("url") {
                    self.found.author_page(page, self.address);
                }
            }
            Data::List(_) | Data::Null | Data::Other => {}
        }
    }
}

/// A review or a product on a list page is not the page, so its author is not the author of the page.
fn is_page(node: &Node) -> bool {
    match node.get("@type") {
        Some(Data::List(types)) => types.iter().any(is_page_type),
        Some(one) => is_page_type(one),
        None => false,
    }
}

fn is_page_type(data: &Data) -> bool {
    let Data::Text(name) = data else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    PAGE_TYPES.iter().any(|ending| lower.ends_with(ending))
}
