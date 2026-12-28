// SPDX-License-Identifier: Apache-2.0
//! The rows a source gives, and the rules every row keeps.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::{Day, Measure};

/// The longest address of a page a row may hold.
pub const LONGEST_ADDRESS: usize = 2_048;

/// The longest query a row may hold.
pub const LONGEST_QUERY: usize = 2_000;

/// The device a search was made on.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Device {
    /// A computer.
    Desktop,
    /// A phone.
    Mobile,
    /// A tablet.
    Tablet,
    /// The source does not split by device.
    Unknown,
}

impl Device {
    /// The name in the API and in the tables.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Mobile => "mobile",
            Self::Tablet => "tablet",
            Self::Unknown => "unknown",
        }
    }
}

/// Clicks, impressions and position of one query and page on one day.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SearchRow {
    /// The query as the source gives it; empty for a source that gives pages only.
    pub query: String,
    /// The full address of the page that was shown.
    pub page: String,
    /// The country code the source gives, in capitals; empty when it does not split by country.
    pub country: String,
    /// The device.
    pub device: Device,
    /// Clicks.
    pub clicks: u64,
    /// Times the page was shown.
    pub impressions: u64,
    /// The average position, 1 for the top; 0 when there were no impressions.
    pub position: f64,
}

/// The totals of one day, country and device, the queries the source hides included.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SearchTotal {
    /// The day.
    pub day: Day,
    /// The country code the source gives, in capitals; empty when it does not split by country.
    pub country: String,
    /// The device.
    pub device: Device,
    /// Clicks.
    pub clicks: u64,
    /// Times a page of the site was shown.
    pub impressions: u64,
    /// The average position, 1 for the top; 0 when there were no impressions.
    pub position: f64,
    /// The source will not change this day again.
    pub settled: bool,
}

/// An amount of money.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Money {
    /// Millionths of the currency.
    pub micros: i64,
    /// The currency code, three capitals.
    pub currency: String,
}

/// Visits that started on one page, from one channel and source, on one day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VisitRow {
    /// The landing page: a path that starts with `/`, or a full address.
    pub page: String,
    /// The channel in the source's own words, when it gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// Where the visits came from: a host in lower case, or the source's own name for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Visits; nothing when the source does not give the measure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sessions: Option<u64>,
    /// People; nothing when the source does not give the measure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub users: Option<u64>,
    /// Goals reached; nothing when the source does not give the measure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_events: Option<u64>,
    /// Money from goals; nothing when the source does not give the measure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revenue: Option<Money>,
}

/// What the index knows of one page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Inspection {
    /// Whether the page is in the index.
    pub indexed: bool,
    /// The verdict in the source's words, such as `PASS` or `NEUTRAL`.
    pub verdict: String,
    /// What the source says about the page's coverage, in its words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<String>,
    /// When the search engine last read the page.
    #[serde(
        default,
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub last_crawl_at: Option<OffsetDateTime>,
    /// The report of the page at the source: an `https` address of the source itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_link: Option<String>,
}

/// Why the source would not say what its index knows of a page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InspectionRefused {
    /// What a person reads.
    pub sentence: String,
    /// Whether asking again later can help.
    pub retry: bool,
}

fn is_address(text: &str) -> bool {
    let web = text.starts_with("https://") || text.starts_with("http://");
    web && text.len() <= LONGEST_ADDRESS && !text.chars().any(char::is_whitespace)
}

fn is_country(code: &str) -> bool {
    let letters = code.bytes().all(|letter| letter.is_ascii_uppercase());
    code.is_empty() || (letters && (2..=3).contains(&code.len()))
}

fn counts_problem(clicks: u64, impressions: u64, position: f64) -> Option<String> {
    if clicks > impressions {
        return Some(format!("{clicks} clicks from {impressions} impressions"));
    }
    let shown = impressions > 0;
    let placed = position.is_finite() && position >= 1.0;
    if shown && !placed {
        return Some(format!("the position {position} of a shown page"));
    }
    if !shown && position != 0.0 {
        return Some(format!("the position {position} of a page never shown"));
    }
    None
}

/// Why a search row breaks the rules, or nothing.
#[must_use]
pub fn check_search_row(row: &SearchRow) -> Option<String> {
    if !is_address(&row.page) {
        return Some(format!("the page {:?} is no full address", row.page));
    }
    if row.query.chars().count() > LONGEST_QUERY {
        return Some("a query longer than 2,000 characters".to_owned());
    }
    if !is_country(&row.country) {
        return Some(format!(
            "the country {:?} is no code in capitals",
            row.country
        ));
    }
    counts_problem(row.clicks, row.impressions, row.position)
}

/// Why a search total breaks the rules, or nothing.
#[must_use]
pub fn check_search_total(total: &SearchTotal) -> Option<String> {
    if !is_country(&total.country) {
        return Some(format!(
            "the country {:?} is no code in capitals",
            total.country
        ));
    }
    counts_problem(total.clicks, total.impressions, total.position)
}

/// Why a visit row breaks the rules of a source that gives these measures, or nothing.
#[must_use]
pub fn check_visit_row(row: &VisitRow, measures: &[Measure], hosts: bool) -> Option<String> {
    let path = row.page.starts_with('/') && row.page.len() <= LONGEST_ADDRESS;
    if !path && !is_address(&row.page) {
        return Some(format!(
            "the page {:?} is no path and no full address",
            row.page
        ));
    }
    let given = [
        (Measure::Sessions, row.sessions.is_some()),
        (Measure::Users, row.users.is_some()),
        (Measure::KeyEvents, row.key_events.is_some()),
        (Measure::Revenue, row.revenue.is_some()),
    ];
    let unsaid = given
        .iter()
        .find(|(measure, has)| *has && !measures.contains(measure));
    if let Some((measure, _)) = unsaid {
        return Some(format!(
            "{measure:?} in a row of a source that does not give it"
        ));
    }
    let money = row.revenue.as_ref().map(|money| money.currency.as_str());
    let currency = money.is_none_or(|code| code.len() == 3 && is_country(code));
    if !currency {
        return Some("revenue without a currency code".to_owned());
    }
    let source = row.source.as_deref().unwrap_or_default();
    if hosts && source != source.to_lowercase() {
        return Some(format!("the source {source:?} is no host in lower case"));
    }
    None
}

/// Why an inspection breaks the rules, or nothing.
#[must_use]
pub fn check_inspection(inspection: &Inspection) -> Option<String> {
    if inspection.verdict.is_empty() {
        return Some("an inspection without a verdict".to_owned());
    }
    let link = inspection.report_link.as_deref();
    if link.is_some_and(|link| !link.starts_with("https://") || !is_address(link)) {
        return Some("a report link that is no https address".to_owned());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> SearchRow {
        SearchRow {
            query: "blue shoes".into(),
            page: "https://example.com/shoes".into(),
            country: "USA".into(),
            device: Device::Mobile,
            clicks: 3,
            impressions: 40,
            position: 4.5,
        }
    }

    #[test]
    fn a_search_row_keeps_its_counts_in_order() {
        assert_eq!(check_search_row(&row()), None);
        let wrong = [
            SearchRow {
                clicks: 41,
                ..row()
            },
            SearchRow {
                position: 0.5,
                ..row()
            },
            SearchRow {
                impressions: 0,
                clicks: 0,
                ..row()
            },
            SearchRow {
                page: "/shoes".into(),
                ..row()
            },
            SearchRow {
                country: "usa".into(),
                ..row()
            },
        ];
        for bad in wrong {
            assert!(check_search_row(&bad).is_some(), "{bad:?}");
        }
        let never_shown = SearchRow {
            clicks: 0,
            impressions: 0,
            position: 0.0,
            ..row()
        };
        assert_eq!(check_search_row(&never_shown), None);
    }

    #[test]
    fn a_visit_row_holds_only_the_measures_its_source_gives() {
        let visit = VisitRow {
            page: "/pricing".into(),
            channel: Some("Organic Search".into()),
            source: Some("www.example.org".into()),
            sessions: Some(12),
            users: Some(10),
            key_events: None,
            revenue: None,
        };
        let some = [Measure::Sessions, Measure::Users];
        assert_eq!(check_visit_row(&visit, &some, true), None);
        let with_money = VisitRow {
            revenue: Some(Money {
                micros: 1_500_000,
                currency: "EUR".into(),
            }),
            ..visit.clone()
        };
        assert!(check_visit_row(&with_money, &some, true).is_some());
        let shouting = VisitRow {
            source: Some("WWW.EXAMPLE.ORG".into()),
            ..visit
        };
        assert!(check_visit_row(&shouting, &some, true).is_some());
        assert_eq!(check_visit_row(&shouting, &some, false), None);
    }

    #[test]
    fn a_report_link_is_an_https_address() {
        let inspection = Inspection {
            indexed: true,
            verdict: "PASS".into(),
            coverage: Some("Submitted and indexed".into()),
            last_crawl_at: None,
            report_link: Some("https://search.example.com/inspect?id=1".into()),
        };
        assert_eq!(check_inspection(&inspection), None);
        let plain = Inspection {
            report_link: Some("http://search.example.com/".into()),
            ..inspection
        };
        assert!(check_inspection(&plain).is_some());
    }
}
