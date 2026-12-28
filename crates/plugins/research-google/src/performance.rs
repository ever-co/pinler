// SPDX-License-Identifier: Apache-2.0
//! The clicks of Search Console, by query and page.

use ever_pinler_core::contract::Answer;
use ever_pinler_research_provider_api::{Observation, Observed};
use ever_pinler_supplier_evidence::observation as observed;
use ever_pinler_supplier_evidence::values::{number, text};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Value, json};
use url::Url;

use crate::Google;
use crate::property::SearchProperty;
use crate::report::{PAGE, Question, as_sent, hosts_of};
use crate::wire::{Row, at};

/// What stays as it is in a part of an address, as `encodeURIComponent` does it.
const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

/// What a row says beside its clicks: its name at Google, and the one it has here.
const FIGURES: [(&str, &str); 3] = [
    ("impressions", "impressions"),
    ("ctr", "ctr"),
    ("position", "averagePosition"),
];

pub(crate) fn address(property: &str) -> Answer<Url> {
    let host = Google::SearchConsole.host();
    let property = utf8_percent_encode(property, COMPONENT);
    crate::wire::address(&format!(
        "https://{host}/webmasters/v3/sites/{property}/searchAnalytics/query"
    ))
}

/// Keeps the pages of a site and of the hosts below it.
pub(crate) fn pages_of(site: &str) -> Value {
    let hosts = hosts_of(site);
    let of_site = json!({
        "dimension": "page",
        "operator": "includingRegex",
        "expression": format!("(?i)^https?://{hosts}(:[0-9]+)?(/|$)"),
    });
    json!([{ "filters": [of_site] }])
}

/// Asks for the rows from `offset` on, those of pages of the site alone.
pub(crate) fn body(question: &Question<'_>, offset: u64) -> Value {
    let [from, to] = question.period.days();
    json!({
        "startDate": from,
        "endDate": to,
        "dimensions": ["query", "page"],
        "rowLimit": PAGE,
        "startRow": offset,
        "dimensionFilterGroups": pages_of(question.site),
    })
}

/// One row, or nothing when its page is not one of the site in the property.
pub(crate) fn observation(
    question: &Question<'_>,
    name: &str,
    property: &SearchProperty,
    row: &Row,
) -> Option<Observation> {
    let keys = row.get("keys");
    let page = text(at(keys, 1));
    if !property.holds(page, question.site) {
        return None;
    }
    let mut details = question.details(name);
    for (sent, here) in FIGURES {
        details = details.known(here, row.get(sent).map(as_sent));
    }
    Some(Observation {
        value: number(row.get("clicks")).map(Observed::Number),
        url: Some(page.to_owned()),
        ..observed("search-clicks", text(at(keys, 0)), details)
    })
}
