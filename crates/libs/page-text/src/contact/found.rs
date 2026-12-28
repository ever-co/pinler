// SPDX-License-Identifier: Apache-2.0
//! The contact points of a page while it is read: each one once, with room kept for every kind.

use std::collections::HashSet;

use ever_pinler_text_rules::address::is_role_email;
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::length::utf16_units;
use url::Url;

use super::{ContactKind, ContactPoint};
use crate::lines::one_line;

const SHORTEST_NAME: usize = 2;
const LONGEST_NAME: usize = 80;

/// Twenty contact points at most, so a page with many authors still gives its addresses and its contact page.
fn most(kind: ContactKind) -> usize {
    match kind {
        ContactKind::Author | ContactKind::AuthorPage => 3,
        ContactKind::ContactPage => 1,
        ContactKind::Email => 13,
    }
}

pub(super) struct Found<'a> {
    page: &'a str,
    points: Vec<ContactPoint>,
    seen: HashSet<(ContactKind, String)>,
}

impl<'a> Found<'a> {
    pub(super) fn new(page: &'a str) -> Self {
        Self {
            page,
            points: Vec::new(),
            seen: HashSet::new(),
        }
    }

    pub(super) fn points(self) -> Vec<ContactPoint> {
        self.points
    }

    pub(super) fn author(&mut self, written: &str) {
        self.add(ContactKind::Author, person_name(written), None);
    }

    pub(super) fn author_page(&mut self, written: &str, page: &Url) {
        let address = web_address(written, page).map(String::from);
        self.add(ContactKind::AuthorPage, address, None);
    }

    pub(super) fn contact_page(&mut self, address: Option<String>) {
        self.add(ContactKind::ContactPage, address, None);
    }

    pub(super) fn email(&mut self, address: Option<String>, label: Option<String>) {
        self.add(ContactKind::Email, address, label);
    }

    fn add(&mut self, kind: ContactKind, value: Option<String>, label: Option<String>) {
        let Some(value) = value else {
            return;
        };
        let lower = value.to_lowercase();
        let same_kind = self.points.iter().filter(|point| point.kind == kind);
        let has_room = same_kind.count() < most(kind);
        let is_new = has_room && self.seen.insert((kind, lower.clone()));
        if !is_new {
            return;
        }
        self.points.push(ContactPoint {
            kind,
            label: label.filter(|label| label.to_lowercase() != lower),
            page: self.page.to_owned(),
            role: kind == ContactKind::Email && is_role_email(&value),
            value,
        });
    }
}

/// A text that can be the name of a person: not a letter, a paragraph or an address.
pub(super) fn person_name(written: &str) -> Option<String> {
    let name = one_line(written);
    let fits = (SHORTEST_NAME..=LONGEST_NAME).contains(&utf16_units(&name));
    let lower = name.to_ascii_lowercase();
    let is_link = lower.starts_with("http:") || lower.starts_with("https:");
    let is_address = name.contains('@') || is_link;
    (fits && !is_address).then_some(name)
}

/// The web address a page names, without the place on the page.
pub(super) fn web_address(written: &str, page: &Url) -> Option<Url> {
    let mut address = page.join(trim(written)).ok()?;
    address.set_fragment(None);
    matches!(address.scheme(), "https" | "http").then_some(address)
}
