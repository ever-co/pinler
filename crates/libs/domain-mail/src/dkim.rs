// SPDX-License-Identifier: Apache-2.0
//! The key that signs the mail of a domain (RFC 6376).

use crate::{Answer, Finding, State, tag};

const LONGEST_SELECTOR: usize = 63;

/// Whether a text can be the name under which a mail service keeps its key.
pub fn is_selector(selector: &str) -> bool {
    let fits = |one: char| one.is_ascii_alphanumeric() || matches!(one, '-' | '_' | '.');
    !selector.is_empty() && selector.len() <= LONGEST_SELECTOR && selector.chars().all(fits)
}

/// The name whose text records hold the key.
pub fn dkim_place(selector: &str, domain: &str) -> String {
    format!("{selector}._domainkey.{domain}")
}

/// Reads the key at a place. With a wanted record, such as a mail service gives it, the key has to be that one.
pub fn dkim(place: &str, answer: &Answer, wanted: Option<&str>) -> Finding {
    let Some(texts) = answer.texts() else {
        return Finding::not_checked(place);
    };
    let Some(record) = texts.into_iter().find(|text| text.contains("p=")) else {
        let problem =
            format!("No DKIM key at {place}: mail signed with this selector cannot be checked.");
        return Finding::one(State::Missing, &problem);
    };
    let key = key(record);
    if key.as_deref() == Some("") {
        let problem = format!("The DKIM key at {place} is withdrawn: its p= is empty.");
        return Finding::one(State::Other, &problem);
    }
    if wanted.is_some_and(|wanted| self::key(wanted) != key) {
        let problem =
            format!("The DKIM key at {place} is another one than the mail service signs with.");
        return Finding::new(State::Other, Some(record), vec![problem]);
    }
    Finding::new(State::Found, Some(record), Vec::new())
}

/// The key without the spaces that a long one gets when it is copied.
fn key(record: &str) -> Option<String> {
    let key = tag(record, "p")?;
    Some(key.split_whitespace().collect())
}
