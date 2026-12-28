// SPDX-License-Identifier: Apache-2.0
//! The pages that a text leads to: which ones, whether somebody asked to try them, and what answered.
//!
//! A link that comes with each message is not among them, and an address that may do something when it is opened is left
//! alone, whoever wrote it. A value in the query of a link is replaced by its example.

mod count;
mod kept;
mod open;
mod rules;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use ever_pinler_templates_api::{LinkTo, TemplateText};
use sea_orm::ActiveEnum as _;
use sha2::{Digest as _, Sha256};
use time::macros::format_description;
use time::{Duration, OffsetDateTime, UtcOffset};
use url::Url;

use super::book::Book;
use super::rules::{About, Finding, filled};
use super::said::{Part, Reading};
use crate::fields::example;
use crate::tables::link;
use crate::tables::link::LinkState;

pub(crate) use kept::{ask, known};
pub(crate) use open::{declared, of_try};
pub(crate) use rules::LinkRules;

/// How many addresses are tried for one text.
pub(crate) const MOST: usize = 50;

/// A try with no answer after that long has ended without one: the job and its one repetition are over.
const LONGEST: Duration = Duration::minutes(11);

/// An address as it is tried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Address {
    pub(crate) page: String,
    pub(crate) key: String,
    /// Where the text leads there, such as `blocks.3`.
    pub(crate) places: Vec<String>,
    /// Whether nobody opens it, because that could use it up.
    pub(crate) is_left_alone: bool,
}

/// What is known of the addresses of a text, by their keys.
pub(crate) type Known = BTreeMap<String, link::Model>;

/// The pages a text leads to, each once, in the order they are read. A mail address is none of them.
pub(crate) fn addresses(rules: &LinkRules, text: &TemplateText) -> Vec<Address> {
    let mut found: Vec<Address> = Vec::new();
    for (place, part) in Reading::of(text).parts {
        let (Part::Link { to, .. } | Part::Button { to, .. }) = part else {
            continue;
        };
        let Some(url) = opened(&to) else {
            continue;
        };
        let page = url.to_string();
        match found.iter_mut().find(|one| one.page == page) {
            Some(one) if one.places.contains(&place) => {}
            Some(one) => one.places.push(place),
            None => found.push(Address {
                key: key_of(&page),
                is_left_alone: rules.may_be_used_up(&url),
                page,
                places: vec![place],
            }),
        }
    }
    found
}

/// The address behind a link with an example in the place of each value.
fn opened(to: &LinkTo) -> Option<Url> {
    let LinkTo::Address { address, values } = to else {
        return None;
    };
    let mut url = Url::parse(address.trim()).ok()?;
    if url.scheme() != "https" {
        return None;
    }
    if !values.is_empty() {
        let mut query = url.query_pairs_mut();
        for value in values {
            query.append_pair(&value.name, example(value.field.as_str()));
        }
    }
    // The server never sees that part.
    url.set_fragment(None);
    Some(url)
}

fn key_of(address: &str) -> String {
    let mut key = String::with_capacity(64);
    for byte in Sha256::digest(address) {
        let _ = write!(key, "{byte:02x}");
    }
    key
}

/// Where the try of an address stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stands {
    /// Nobody asked for one, or it is over.
    Over,
    Now,
    /// It waits for that time, because a limit was reached.
    Later(OffsetDateTime),
}

impl Stands {
    pub(crate) fn of(link: &link::Model, now: OffsetDateTime) -> Self {
        let has_answer = link.tried_at.is_some_and(|tried| tried >= link.asked_at);
        match link.later_at {
            _ if has_answer => Self::Over,
            Some(at) if now < at => Self::Later(at),
            later if now - later.unwrap_or(link.asked_at) < LONGEST => Self::Now,
            _ => Self::Over,
        }
    }
}

/// What the rules say about the last answer of each address.
pub(crate) fn found(
    book: &Book,
    about: &About<'_>,
    addresses: &[Address],
    known: &Known,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for address in addresses {
        let Some(link) = known.get(&address.key) else {
            continue;
        };
        let name = match link.state {
            Some(LinkState::Gone) => "link-is-gone",
            Some(LinkState::NotReached) => "link-not-reached",
            Some(LinkState::Works | LinkState::Unclear | LinkState::NotOpened) | None => continue,
        };
        let (Some(rule), Some(tried)) = (book.rule(name, about), link.tried_at) else {
            continue;
        };
        let status = link.status.map(|status| status.to_string());
        let why_not = link.why_not.map(|why_not| why_not.to_value());
        let because = why_not.and_then(|why_not| rule.because.get(&why_not));
        let site = link.led_to.as_deref();
        let mut says = filled(
            because.unwrap_or(&rule.says),
            &[
                ("address", site.unwrap_or(&address.page)),
                ("status", status.as_deref().unwrap_or_default()),
                ("time", &moment(tried)),
            ],
        );
        if let (Some(site), Some(before)) = (site, &rule.after_redirects) {
            let before = filled(before, &[("address", &address.page), ("site", site)]);
            says = format!("{before} {says}");
        }
        findings.extend(address.places.iter().map(|place| Finding {
            rule: name.to_owned(),
            holds: rule.holds,
            says: says.clone(),
            place: Some(place.clone()),
        }));
    }
    findings
}

/// A moment inside a sentence. Nobody here knows where the reader is.
fn moment(at: OffsetDateTime) -> String {
    let form =
        format_description!("[hour]:[minute] UTC on [day padding:none] [month repr:long] [year]");
    let text = at.to_offset(UtcOffset::UTC).format(form);
    text.unwrap_or_else(|_| at.to_string())
}

#[cfg(test)]
mod tests;
