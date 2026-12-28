// SPDX-License-Identifier: Apache-2.0
//! The visits of Google Analytics 4, by landing page.

use ever_pinler_core::contract::Answer;
use ever_pinler_research_provider_api::{Observation, Observed};
use ever_pinler_stable_json::number as written;
use ever_pinler_supplier_evidence::observation as observed;
use ever_pinler_supplier_evidence::values::{number, rows, text};
use serde_json::{Number, Value, json};
use url::Url;

use crate::Google;
use crate::report::{PAGE, Question, hosts_of};
use crate::wire::Row;

const LANDING_PAGE: &str = "landingPagePlusQueryString";

pub(crate) fn address(property: &str) -> Answer<Url> {
    let host = Google::Analytics.host();
    crate::wire::address(&format!(
        "https://{host}/v1beta/properties/{property}:runReport"
    ))
}

/// Asks for the rows from `offset` on, those of the hosts of the site alone.
pub(crate) fn body(question: &Question<'_>, offset: u64) -> Value {
    let [from, to] = question.period.days();
    json!({
        "dateRanges": [{ "startDate": from, "endDate": to }],
        "dimensions": [{ "name": LANDING_PAGE }],
        "dimensionFilter": of_site(question.site),
        "metrics": [{ "name": "sessions" }, { "name": "activeUsers" }],
        "limit": PAGE.to_string(),
        "offset": offset.to_string(),
        "orderBys": [{ "dimension": { "dimensionName": LANDING_PAGE } }],
    })
}

/// Keeps the visits of the hosts of a site.
pub(crate) fn of_site(site: &str) -> Value {
    let hosts = json!({
        "matchType": "FULL_REGEXP",
        "value": hosts_of(site),
        "caseSensitive": false,
    });
    json!({ "filter": { "fieldName": "hostName", "stringFilter": hosts } })
}

/// One row.
pub(crate) fn observation(question: &Question<'_>, property: &str, row: &Row) -> Observation {
    let page = rows(row.get("dimensionValues")).next();
    let page = text(page.and_then(|page| page.get("value")));
    let mut figures = rows(row.get("metricValues")).map(|figure| count(figure.get("value")));
    let sessions = figures.next().flatten();
    let users = figures.next().flatten();
    let details = question.details(property).with("activeUsers", users);
    Observation {
        value: sessions.map(Observed::Number),
        ..observed("analytics-sessions", page, details)
    }
}

/// Whether the rows up to here are all there are. Google says how many the report has.
pub(crate) fn is_all(answer: &Row, read: u64) -> bool {
    let count = number(answer.get("rowCount")).and_then(|count| count.as_u64());
    count.is_some_and(|count| count <= read)
}

/// Google writes a count as a text of digits.
fn count(value: Option<&Value>) -> Option<Number> {
    let digits = text(value);
    let is_count = !digits.is_empty() && digits.bytes().all(|sign| sign.is_ascii_digit());
    let count = is_count.then(|| digits.parse::<f64>().ok()).flatten()?;
    written(count).as_number().cloned()
}
