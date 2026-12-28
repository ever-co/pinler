// SPDX-License-Identifier: Apache-2.0
//! An address and its marks.

use ever_pinler_host_rules::{bare_host, belongs_to_site, project_host};
use url::{Url, form_urlencoded};

use crate::{LONGEST_LINK, Mark, Marks, Refused, mark_named};

/// Writes marks into the address of a page of one of these sites. A site covers the ones below it.
///
/// Everything else of the address stays as it was written. A link that has a mark already keeps those it has and gets
/// no others, so writing twice changes nothing.
pub fn mark_link(address: &str, marks: &Marks, sites: &[&str]) -> Result<String, Refused> {
    let marks = marks.checked()?;
    let address = address.trim();
    let host = host_of_page(address).ok_or(Refused::NoPage)?;
    let mut own = sites.iter().filter_map(|site| project_host(site).ok());
    if !own.any(|site| belongs_to_site(&host, &bare_host(&site))) {
        let first = sites.first().copied().unwrap_or_default();
        return Err(Refused::NotYourSite(first.to_owned()));
    }
    let marked = if has_marks(address) {
        address.to_owned()
    } else {
        with_marks(address, &marks)
    };
    if marked.chars().count() > LONGEST_LINK {
        return Err(Refused::LinkTooLong);
    }
    Ok(marked)
}

/// What stands between the `?` and the `#`.
pub(crate) fn query(address: &str) -> &str {
    let (page, _) = without_fragment(address);
    page.split_once('?').map_or("", |(_, query)| query)
}

fn without_fragment(address: &str) -> (&str, &str) {
    let place = address.find('#').unwrap_or(address.len());
    address.split_at(place)
}

fn has_marks(address: &str) -> bool {
    form_urlencoded::parse(query(address).as_bytes()).any(|(name, _)| mark_named(&name).is_some())
}

fn with_marks(address: &str, marks: &Marks) -> String {
    let mut written = form_urlencoded::Serializer::new(String::new());
    for mark in Mark::ALL {
        if let Some(value) = marks.get(mark) {
            written.append_pair(mark.name(), value);
        }
    }
    let written = written.finish();
    if written.is_empty() {
        return address.to_owned();
    }
    let (page, fragment) = without_fragment(address);
    let joined = match page.split_once('?') {
        None => "?",
        Some((_, query)) if query.is_empty() || query.ends_with('&') => "",
        Some(_) => "&",
    };
    format!("{page}{joined}{written}{fragment}")
}

fn host_of_page(address: &str) -> Option<String> {
    let url = Url::parse(address).ok()?;
    let is_web = matches!(url.scheme(), "https" | "http");
    let signs_in = !url.username().is_empty() || url.password().is_some();
    // A reader of addresses passes over a line break, and a mail would not.
    let is_one_line = !address.contains(char::is_control);
    (is_web && !signs_in && is_one_line)
        .then(|| url.host_str().map(bare_host))
        .flatten()
}
