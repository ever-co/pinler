// SPDX-License-Identifier: Apache-2.0
//! Whom a pitch goes to.

use std::collections::HashSet;

use ever_pinler_page_text::{ContactKind, ContactPoint};

/// The address a pitch goes to unless the person names another: one the page itself shows, before one of its contact
/// page.
pub(crate) fn default_recipient<'a>(
    contacts: &'a [ContactPoint],
    page: &str,
) -> Option<&'a ContactPoint> {
    let mut addresses = contacts
        .iter()
        .filter(|contact| contact.kind == ContactKind::Email);
    let first = addresses.clone().next();
    addresses.find(|contact| contact.page == page).or(first)
}

/// The contact points of a page with those of its contact page it does not have. Two of the added ones may be the
/// same.
pub(crate) fn merge_contacts(
    first: Vec<ContactPoint>,
    more: Vec<ContactPoint>,
) -> Vec<ContactPoint> {
    let known: HashSet<(ContactKind, String)> = first.iter().map(key).collect();
    let added = more
        .into_iter()
        .filter(|point| !known.contains(&key(point)));
    let mut merged = first;
    merged.extend(added);
    merged
}

fn key(point: &ContactPoint) -> (ContactKind, String) {
    (point.kind, point.value.to_lowercase())
}
