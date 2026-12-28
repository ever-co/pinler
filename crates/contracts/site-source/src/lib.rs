// SPDX-License-Identifier: Apache-2.0
//! The seam for a customer's own search and visit data, `site.source@1`.
//!
//! A source is one outside service that holds data of the customer's site: search rows of a search engine's console,
//! visits of an analytics service, the index state of a page. The workspace connects its own account to the plugin of
//! that service; the host keeps the key and opens it only inside the plugin. The module `site-data` asks a source for
//! one day at a time and stores what it gets, so every operation only reads and may be sent again.
//!
//! A source says in [`SourceDescription`] what it gives. An operation for something it does not give answers the
//! permanent error of `not_offered`. A refused account is the halt error [`ACCOUNT_REFUSED`] with a sentence for a
//! person; a busy service is a retry with a wait. A question for the figures of a site the source cannot tell from the
//! rest of a property is the permanent error [`SITE_NOT_SUPPORTED`], never the figures of the whole property.

mod day;
#[cfg(feature = "fake")]
pub mod fake;
mod rows;
mod scope;
#[cfg(feature = "testing")]
pub mod testing;

pub use day::Day;
pub use rows::{
    Device, Inspection, InspectionRefused, LONGEST_ADDRESS, LONGEST_QUERY, Money, SearchRow,
    SearchTotal, VisitRow, check_inspection, check_search_row, check_search_total, check_visit_row,
};

use ever_pinler_core::contract;
use ever_pinler_core::contract::{CallError, Nothing};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The code of the halt error for an account the service refused.
pub const ACCOUNT_REFUSED: &str = "account_refused";

/// The code of the permanent error for a page token the source did not give.
pub const UNKNOWN_PAGE_TOKEN: &str = "unknown_page_token";

/// The code of the permanent error for a site whose figures the source cannot tell from the rest of the property.
pub const SITE_NOT_SUPPORTED: &str = "site_not_supported";

/// The verdict of an index that said nothing of a page, as Search Console names it. Whether the page is in the index
/// stays open then.
pub const NO_VERDICT: &str = "VERDICT_UNSPECIFIED";

/// The most days one question for totals may span.
pub const LONGEST_RANGE: u32 = 31;

/// What a source gives.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DataKind {
    /// Clicks, impressions and positions of a search engine.
    Search,
    /// Visits to the site.
    Visits,
    /// Whether a page is in the search engine's index.
    Index,
}

/// Where a search result was shown. A source gives the types it has.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SearchType {
    /// The usual list of results.
    Web,
    /// Image results.
    Image,
    /// Video results.
    Video,
    /// The news part of the results.
    News,
    /// The feed of a search engine's app.
    Discover,
    /// A search engine's own news service.
    GoogleNews,
}

impl SearchType {
    /// The name in the API and in the tables.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::Image => "image",
            Self::Video => "video",
            Self::News => "news",
            Self::Discover => "discover",
            Self::GoogleNews => "google_news",
        }
    }
}

/// A measure of visits.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Measure {
    /// Visits that started on the page.
    Sessions,
    /// People, as the service counts them.
    Users,
    /// Actions the customer marked as goals: sign-ups, purchases.
    KeyEvents,
    /// Money from those actions.
    Revenue,
}

/// What a source gives, and its limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SourceDescription {
    /// What it gives, at least one.
    pub gives: Vec<DataKind>,
    /// The search engine its search rows and index answers come from, such as `google` or `bing`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// The search types it gives; empty when it gives no search rows.
    #[serde(default)]
    pub search_types: Vec<SearchType>,
    /// How many days back it gives data.
    pub keeps_days: u32,
    /// How many of the last days it may still change.
    pub corrects_days: u32,
    /// The most rows it gives for one day and search type, where it has a limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows_per_day: Option<u32>,
    /// How many pages it inspects per property and day, for a source that gives the index.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inspections_per_day: Option<u32>,
    /// How many pages it inspects per property and minute.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inspections_per_minute: Option<u32>,
    /// The measures of visits it gives; empty when it gives no visits.
    #[serde(default)]
    pub measures: Vec<Measure>,
    /// Whether its visit rows name the host a visit came from.
    #[serde(default)]
    pub source_hosts: bool,
}

/// How a property covers a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScopeKind {
    /// A domain and every host under it. The value is the domain.
    Domain,
    /// The addresses that start with the value, a full address with its scheme and path.
    Prefix,
    /// One site. The value is its host.
    Site,
}

/// What a property covers.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct PropertyScope {
    /// How.
    pub kind: ScopeKind,
    /// A host in lower case, or for [`ScopeKind::Prefix`] a full address.
    pub value: String,
}

/// What the account can read for one site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SourceProperty {
    /// Its id at the service, which every other operation takes.
    pub id: String,
    /// What a person recognises it by.
    pub label: String,
    /// What it covers.
    pub scope: PropertyScope,
}

/// One day of search rows of one search type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SearchDayAsk {
    /// The property.
    pub property: String,
    /// The day.
    pub day: Day,
    /// The search type.
    pub search_type: SearchType,
    /// Where the page starts: the `next` of the page before, or nothing for the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
}

/// A page of the search rows of one day.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SearchDayPage {
    /// The rows, each with a key of its own on this day.
    pub rows: Vec<SearchRow>,
    /// Where the next page starts, or nothing after the last one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    /// The source stopped at its row limit, so the rows of this day are not all there.
    pub cut: bool,
    /// The source will not change this day again.
    pub settled: bool,
}

/// The totals of some days of one search type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SearchTotalsAsk {
    /// The property.
    pub property: String,
    /// The first day.
    pub first: Day,
    /// The last day, at most [`LONGEST_RANGE`] days after the first.
    pub last: Day,
    /// The search type.
    pub search_type: SearchType,
    /// The host of the site the figures are for. A property that holds more than this site, such as a domain with a
    /// project below it, gives those of this site and the hosts below it alone; a source that cannot tell them apart
    /// answers [`SITE_NOT_SUPPORTED`]. Without it the whole property is asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
}

/// One day of visit rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VisitDayAsk {
    /// The property.
    pub property: String,
    /// The day.
    pub day: Day,
    /// Where the page starts: the `next` of the page before, or nothing for the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    /// The host of the site the figures are for. A property that holds more than this site, such as a domain with a
    /// project below it, gives those of this site and the hosts below it alone; a source that cannot tell them apart
    /// answers [`SITE_NOT_SUPPORTED`]. Without it the whole property is asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
}

/// A page of the visit rows of one day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VisitDayPage {
    /// The rows.
    pub rows: Vec<VisitRow>,
    /// Where the next page starts, or nothing after the last one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    /// The source may not count every visit of this day: it stopped at its row limit, held rows back, or estimated the
    /// figures from a part of the visits.
    pub cut: bool,
    /// The source will not change this day again.
    pub settled: bool,
}

/// One page to look up in the index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InspectAsk {
    /// The property.
    pub property: String,
    /// The full address of the page.
    pub address: String,
}

contract! {
    /// A source of the customer's own data, connected by a workspace with its own account.
    ///
    /// Every operation only reads, so a repeat does no harm; an inspection only uses quota.
    pub trait SiteSource = "site.source" @ 1, Connection {
        /// What it gives and its limits. It calls nobody.
        fn describe(Nothing) -> SourceDescription as "describe", resend Safe;
        /// What the account can read.
        fn properties(Nothing) -> Vec<SourceProperty> as "properties", resend Safe;
        /// A page of the search rows of one day and search type.
        fn search_day(SearchDayAsk) -> SearchDayPage as "search-day", resend Safe;
        /// The totals per day, country and device of some days, with the queries the source hides.
        fn search_totals(SearchTotalsAsk) -> Vec<SearchTotal> as "search-totals", resend Safe;
        /// A page of the visit rows of one day.
        fn visit_day(VisitDayAsk) -> VisitDayPage as "visit-day", resend Safe;
        /// What the index knows of one page, or why the source would not say.
        fn inspect(InspectAsk) -> Result<Inspection, InspectionRefused> as "inspect", resend Safe;
        /// Whether the account is enough. It calls nobody.
        fn configured(Nothing) -> bool as "configured", resend Safe;
    }
}

/// The halt error for an account the service refused, with the sentence a person reads.
#[must_use]
pub fn account_refused(sentence: &str) -> CallError {
    CallError::halt(ACCOUNT_REFUSED, sentence.to_owned()).person(sentence.to_owned())
}

/// The permanent error for a page token the source did not give.
#[must_use]
pub fn unknown_page_token(token: &str) -> CallError {
    let log = format!("the page token {token:?} was not given by this source");
    CallError::permanent(UNKNOWN_PAGE_TOKEN, log)
}

/// The permanent error for a site whose figures the source cannot tell from the rest of the property.
#[must_use]
pub fn site_not_supported(property: &str, site: &str) -> CallError {
    let sentence = format!("This source cannot give the figures of {site} apart from {property}.");
    CallError::permanent(SITE_NOT_SUPPORTED, sentence.clone()).person(sentence)
}

/// Refuses a question for a site that is not all the property holds, for a source that only gives whole properties.
pub fn only_whole(scope: &PropertyScope, site: Option<&str>) -> Result<(), CallError> {
    match site {
        Some(site) if !scope.is_of_site(site) => Err(site_not_supported(&scope.value, site)),
        _ => Ok(()),
    }
}

/// The days of a question for totals when they are in order and at most [`LONGEST_RANGE`] apart, else a permanent
/// error.
pub fn checked_range(ask: &SearchTotalsAsk) -> Result<u32, CallError> {
    let span = ask.first.days_to(ask.last);
    let fits = (0..i64::from(LONGEST_RANGE)).contains(&span);
    if !fits {
        let log = format!(
            "{} to {} is no range of 1 to {LONGEST_RANGE} days",
            ask.first, ask.last
        );
        return Err(CallError::permanent("invalid_range", log));
    }
    let days = u32::try_from(span + 1).unwrap_or(LONGEST_RANGE);
    Ok(days)
}

/// What contradicts itself in a description, as sentences for a test.
#[must_use]
pub fn description_problems(description: &SourceDescription) -> Vec<String> {
    let mut problems = Vec::new();
    let gives = |kind| description.gives.contains(&kind);
    if description.gives.is_empty() {
        problems.push("it gives nothing".to_owned());
    }
    let searches = gives(DataKind::Search) || gives(DataKind::Index);
    if searches && description.engine.as_deref().is_none_or(str::is_empty) {
        problems.push("search rows or index answers without the engine they come from".to_owned());
    }
    if gives(DataKind::Search) == description.search_types.is_empty() {
        problems.push("search types without search rows, or search rows without types".to_owned());
    }
    if gives(DataKind::Visits) == description.measures.is_empty() {
        problems.push("measures without visits, or visits without measures".to_owned());
    }
    if gives(DataKind::Index) != description.inspections_per_day.is_some() {
        problems
            .push("a daily number of inspections without the index, or the other way".to_owned());
    }
    if description.corrects_days > description.keeps_days || description.keeps_days == 0 {
        problems.push("it corrects more days than it keeps, or keeps none".to_owned());
    }
    problems
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Failure, Resend};
    use time::macros::date;

    use super::*;

    #[test]
    fn every_operation_only_reads() {
        let operations = <dyn SiteSource as Contract>::operations();
        let names: Vec<&str> = operations.iter().map(|one| one.name.as_str()).collect();
        let expected = [
            "describe",
            "properties",
            "search-day",
            "search-totals",
            "visit-day",
            "inspect",
            "configured",
        ];
        assert_eq!(names, expected);
        assert!(operations.iter().all(|one| one.resend == Resend::Safe));
        let name = <dyn SiteSource as Contract>::CONTRACT.to_string();
        assert_eq!(name, "site.source@1");
    }

    #[test]
    fn a_range_of_totals_spans_one_to_thirty_one_days() {
        let ask = |first, last| SearchTotalsAsk {
            property: "sc-domain:example.com".into(),
            first: Day(first),
            last: Day(last),
            search_type: SearchType::Web,
            site: None,
        };
        let one = ask(date!(2026 - 03 - 01), date!(2026 - 03 - 01));
        assert_eq!(checked_range(&one), Ok(1));
        let month = ask(date!(2026 - 03 - 01), date!(2026 - 03 - 31));
        assert_eq!(checked_range(&month), Ok(31));
        let backwards = ask(date!(2026 - 03 - 02), date!(2026 - 03 - 01));
        let too_long = ask(date!(2026 - 03 - 01), date!(2026 - 04 - 01));
        for wrong in [backwards, too_long] {
            let refused = checked_range(&wrong).expect_err("refused");
            assert_eq!(refused.kind, Failure::Permanent);
        }
    }

    #[test]
    fn a_refused_account_stops_everything_with_a_sentence() {
        let refused = account_refused("Google refused the saved Search Console sign-in.");
        assert_eq!(refused.kind, Failure::Halt);
        assert_eq!(refused.code, ACCOUNT_REFUSED);
    }

    #[test]
    fn a_source_of_whole_properties_refuses_a_part_of_one() {
        let scope = |kind, value: &str| PropertyScope {
            kind,
            value: value.to_owned(),
        };
        let domain = scope(ScopeKind::Domain, "example.com");
        for whole in [None, Some("example.com"), Some("Example.com")] {
            assert_eq!(only_whole(&domain, whole), Ok(()), "{whole:?}");
        }
        let refused = only_whole(&domain, Some("shop.example.com")).expect_err("refused");
        assert_eq!(refused.kind, Failure::Permanent);
        assert_eq!(refused.code, SITE_NOT_SUPPORTED);
        let sentence =
            "This source cannot give the figures of shop.example.com apart from example.com.";
        assert_eq!(refused.person.as_deref(), Some(sentence));
        let site = scope(ScopeKind::Site, "example.com");
        assert_eq!(only_whole(&site, Some("www.example.com")), Ok(()));
        assert!(only_whole(&site, Some("shop.example.com")).is_err());
        let address = scope(ScopeKind::Prefix, "https://shop.example.com/en/");
        assert_eq!(only_whole(&address, Some("shop.example.com")), Ok(()));
        assert!(only_whole(&address, Some("example.com")).is_err());
    }

    #[test]
    fn a_description_that_contradicts_itself_is_found() {
        let search = SourceDescription {
            gives: vec![DataKind::Search, DataKind::Index],
            engine: Some("google".into()),
            search_types: vec![SearchType::Web],
            keeps_days: 480,
            corrects_days: 4,
            rows_per_day: Some(50_000),
            inspections_per_day: Some(2_000),
            inspections_per_minute: Some(600),
            measures: Vec::new(),
            source_hosts: false,
        };
        assert_eq!(description_problems(&search), Vec::<String>::new());
        let mut wrong = search.clone();
        wrong.engine = None;
        wrong.measures = vec![Measure::Sessions];
        wrong.inspections_per_day = None;
        wrong.corrects_days = 500;
        assert_eq!(description_problems(&wrong).len(), 4);
        let nothing = SourceDescription {
            gives: Vec::new(),
            search_types: Vec::new(),
            ..search
        };
        assert!(description_problems(&nothing).contains(&"it gives nothing".to_owned()));
    }
}
