// SPDX-License-Identifier: Apache-2.0
//! The ways a page shows to reach whoever runs it.

mod authors;
mod found;
mod links;
mod structured;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::page::{NodeId, Page, nothing};
use found::Found;

const UNREAD: [&str; 5] = ["script", "style", "noscript", "template", "svg"];

/// What a contact point names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContactKind {
    /// The name of an author.
    Author,
    /// The address of a page about an author.
    AuthorPage,
    /// The address of the contact page of the site.
    ContactPage,
    /// An e-mail address.
    Email,
}

/// A way to reach whoever runs a page, as the page itself shows it. Nothing is guessed or verified.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactPoint {
    /// What it names.
    pub kind: ContactKind,
    /// An e-mail address, a person's name or a page address.
    pub value: String,
    /// The text of the link to an address, when it says more than the value.
    pub label: Option<String>,
    /// The page it was found on.
    pub page: String,
    /// A shared mailbox such as `editor@`, and not one person's address. Never set for another kind.
    pub role: bool,
}

/// The contact points a page shows: its authors from the structured data and the byline, one contact page of the same
/// site, and the addresses of its mail links and its text, in this order.
///
/// `page` is the address the page was read from. Links that name no site of their own are read against it.
pub fn contact_points(html: &str, page: &str) -> Vec<ContactPoint> {
    let content = Page::read(html);
    let mut found = Found::new(page);
    if let Ok(address) = Url::parse(page) {
        structured::authors(&content, &mut found, &address);
        authors::bylines(&content, &mut found, &address);
        found.contact_page(links::contact_page(&content, &address, page));
    }
    links::mail_links(&content, &mut found);
    links::written_addresses(&content, &mut found);
    found.points()
}

/// When a page says it was published, as it writes it: in a tag of its head, in the data it holds for machines, or in the
/// first time it marks as its own.
pub fn published(html: &str) -> Option<String> {
    let page = Page::read(html);
    published_in_head(&page)
        .or_else(|| structured::published(&page))
        .or_else(|| marked_time(&page))
}

fn published_in_head(page: &Page) -> Option<String> {
    let names = [
        "article:published_time",
        "datepublished",
        "date",
        "dc.date.issued",
    ];
    let of = |node: NodeId, name: &str| page.attribute(node, name).unwrap_or_default();
    page.named("meta", nothing)
        .find(|meta| {
            let written = ["property", "name", "itemprop"].map(|key| of(*meta, key));
            written
                .iter()
                .any(|name| names.contains(&name.to_ascii_lowercase().as_str()))
        })
        .map(|meta| of(meta, "content").to_owned())
        .filter(|date| !date.is_empty())
}

fn marked_time(page: &Page) -> Option<String> {
    page.named("time", nothing)
        .filter(|time| page.attribute(*time, "itemprop") == Some("datePublished"))
        .find_map(|time| page.attribute(time, "datetime"))
        .map(str::to_owned)
}

fn is_unread(page: &Page, node: NodeId) -> bool {
    page.is_one_of(node, &UNREAD)
}
