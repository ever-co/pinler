// SPDX-License-Identifier: Apache-2.0
//! The source over one account: the sites it reads, the rows of the top queries of a day and the totals of every
//! query.

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::{Verified, not_offered};
use ever_pinler_site_source_api::{
    ACCOUNT_REFUSED, DataKind, Day, Device, InspectAsk, Inspection, InspectionRefused,
    LONGEST_ADDRESS, PropertyScope, ScopeKind, SearchDayAsk, SearchDayPage, SearchRow, SearchTotal,
    SearchTotalsAsk, SearchType, SiteSource, SourceDescription, SourceProperty, VisitDayAsk,
    VisitDayPage, account_refused, checked_range, only_whole, unknown_page_token,
};
use url::Url;

use crate::wire::{Account, KEY_REFUSED, QueryStats, SITE_REFUSED, Site, Traffic, read, send};

/// The top queries one page of rows asks the pages of; a page asks more while it has no rows yet.
pub const QUERIES_PER_PAGE: usize = 20;
/// How far back the first import reads. The reference does not say how far back Bing answers; its own screens show
/// six months.
const KEEPS_DAYS: u32 = 180;
/// The reference says the figures of queries and pages are updated every week, so a day may change for a week and a
/// day after it.
const CORRECTS_DAYS: u32 = 8;
/// The start of a page token: the place in the list of top queries.
const TOKEN: &str = "queries:";

/// The source of one account.
#[derive(Clone)]
pub struct BingSource {
    host: HostHandle,
}

/// A site Bing refused in the list of sites, which only a refused key gets.
fn key_refused(error: CallError) -> CallError {
    if error.code == SITE_REFUSED {
        return account_refused(KEY_REFUSED);
    }
    error
}

impl BingSource {
    /// The source with the account and the client of this handle.
    #[must_use]
    pub fn new(host: HostHandle) -> Self {
        Self { host }
    }

    /// Whether Bing takes the saved key, with how many sites it reads.
    pub(crate) async fn verify(&self) -> Answer<Verified> {
        match self.sites().await {
            Ok(sites) => {
                let note = format!(
                    "The key reads {} sites at Bing Webmaster Tools.",
                    sites.len()
                );
                Ok(Verified::Works { note: Some(note) })
            }
            Err(error) if error.code == ACCOUNT_REFUSED => {
                let sentence = error.person.unwrap_or(error.log);
                Ok(Verified::Refused { sentence })
            }
            Err(error) => Err(error),
        }
    }

    /// Every verified site of the key, each once.
    async fn sites(&self) -> Answer<Vec<SourceProperty>> {
        let account = Account::of(&self.host)?;
        let body = send(&self.host, account.sites()?)
            .await
            .map_err(key_refused)?;
        let sites: Vec<Site> = read(&body)?;
        let mut seen = BTreeSet::new();
        let properties = sites
            .iter()
            .filter_map(property_of)
            .filter(|property| seen.insert(property.id.clone()))
            .collect();
        Ok(properties)
    }

    /// The figures of the top queries of a site on one day.
    async fn queries_on(&self, account: &Account, site: &str, day: Day) -> Answer<Vec<QueryStats>> {
        let body = send(&self.host, account.queries(site)?).await?;
        let all: Vec<QueryStats> = read(&body)?;
        Ok(all
            .into_iter()
            .filter(|row| row.day() == Some(day))
            .collect())
    }

    /// The rows of one day, from the place in the list of top queries the token names.
    async fn day_of(&self, site: &str, day: Day, start: usize) -> Answer<SearchDayPage> {
        let account = Account::of(&self.host)?;
        let queries = self.queries_on(&account, site, day).await?;
        let top = top_queries(&queries, account.top);
        let cut = top.len() < distinct(&queries);
        let mut rows = Vec::new();
        let mut at = start;
        while rows.is_empty() && at < top.len() {
            let end = (at + QUERIES_PER_PAGE).min(top.len());
            for query in &top[at..end] {
                let body = send(&self.host, account.pages_of(site, query)?).await?;
                let pages: Vec<QueryStats> = read(&body)?;
                rows.extend(rows_of(query, &pages, day));
            }
            at = end;
        }
        let next = (at < top.len()).then(|| format!("{TOKEN}{at}"));
        Ok(SearchDayPage {
            rows,
            next,
            cut,
            settled: self.settled(day),
        })
    }

    /// The totals of the days of a question: clicks and impressions of every query, placed at the average position of
    /// the queries Bing lists. A day with impressions but no listed query yet has no position, and waits for them.
    async fn totals_of(&self, site: &str, first: Day, last: Day) -> Answer<Vec<SearchTotal>> {
        let account = Account::of(&self.host)?;
        let body = send(&self.host, account.traffic(site)?).await?;
        let traffic: Vec<Traffic> = read(&body)?;
        let body = send(&self.host, account.queries(site)?).await?;
        let queries: Vec<QueryStats> = read(&body)?;
        let positions = positions_by_day(&queries);
        let mut by_day: BTreeMap<Day, (u64, u64)> = BTreeMap::new();
        for row in &traffic {
            let Some(day) = row.day().filter(|day| (first..=last).contains(day)) else {
                continue;
            };
            let sum = by_day.entry(day).or_default();
            *sum = (sum.0 + row.clicks, sum.1 + row.impressions);
        }
        let totals = by_day
            .into_iter()
            .filter_map(|(day, (clicks, impressions))| {
                let position = match impressions {
                    0 => 0.0,
                    _ => positions.get(&day).copied()?,
                };
                Some(SearchTotal {
                    day,
                    country: String::new(),
                    device: Device::Unknown,
                    clicks: clicks.min(impressions),
                    impressions,
                    position,
                    settled: self.settled(day),
                })
            })
            .collect();
        Ok(totals)
    }

    /// Whether Bing will not change a day again.
    fn settled(&self, day: Day) -> bool {
        let today = Day(self.host.now().date());
        day < today.minus(CORRECTS_DAYS - 1)
    }
}

/// What Bing gives.
fn description() -> SourceDescription {
    SourceDescription {
        gives: vec![DataKind::Search],
        engine: Some("bing".to_owned()),
        search_types: vec![SearchType::Web],
        keeps_days: KEEPS_DAYS,
        corrects_days: CORRECTS_DAYS,
        rows_per_day: None,
        inspections_per_day: None,
        inspections_per_minute: None,
        measures: Vec::new(),
        source_hosts: false,
    }
}

/// What a site covers: the addresses that start with its own.
fn scope_of(written: &str) -> Option<PropertyScope> {
    let address = Url::parse(written).ok()?;
    let scope = PropertyScope {
        kind: ScopeKind::Prefix,
        value: address.into(),
    };
    scope.is_well_made().then_some(scope)
}

/// A verified site of the list as a property.
fn property_of(site: &Site) -> Option<SourceProperty> {
    if !site.is_verified {
        return None;
    }
    let written = site.url.trim();
    Some(SourceProperty {
        id: written.to_owned(),
        label: written.to_owned(),
        scope: scope_of(written)?,
    })
}

/// The site of a property this source gave: a web address, as `siteUrl` takes it.
fn site_in(property: &str) -> Answer<&str> {
    let web =
        Url::parse(property).is_ok_and(|address| matches!(address.scheme(), "http" | "https"));
    if web {
        return Ok(property);
    }
    let log = format!("{property:?} is no site at Bing Webmaster Tools");
    Err(CallError::permanent("unknown_property", log))
}

/// The place in the list of top queries a page token names.
fn start_of(token: Option<&str>) -> Answer<usize> {
    let Some(token) = token else {
        return Ok(0);
    };
    let place = token.strip_prefix(TOKEN).and_then(|at| at.parse().ok());
    place.ok_or_else(|| unknown_page_token(token))
}

/// How many queries the figures of a day name.
fn distinct(queries: &[QueryStats]) -> usize {
    queries
        .iter()
        .map(|row| row.query.trim())
        .filter(|query| !query.is_empty())
        .collect::<BTreeSet<_>>()
        .len()
}

/// The queries of a day with the most clicks, then the most impressions, at most `top` of them.
fn top_queries(queries: &[QueryStats], top: u32) -> Vec<String> {
    let mut summed: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
    for row in queries {
        let query = row.query.trim();
        if query.is_empty() {
            continue;
        }
        let sum = summed.entry(query).or_default();
        *sum = (sum.0 + row.clicks, sum.1 + row.impressions);
    }
    let mut ranked: Vec<(&str, (u64, u64))> = summed.into_iter().collect();
    ranked.sort_by_key(|(query, (clicks, impressions))| {
        (Reverse(*clicks), Reverse(*impressions), *query)
    });
    let most = usize::try_from(top).unwrap_or(usize::MAX);
    ranked
        .into_iter()
        .take(most)
        .map(|(query, _)| query.to_owned())
        .collect()
}

/// The impressions-weighted average position of the listed queries of each day.
fn positions_by_day(queries: &[QueryStats]) -> BTreeMap<Day, f64> {
    let mut weighted: BTreeMap<Day, (f64, u64)> = BTreeMap::new();
    for row in queries {
        let (Some(day), Some(position)) = (row.day(), row.position()) else {
            continue;
        };
        if row.impressions == 0 {
            continue;
        }
        let sum = weighted.entry(day).or_default();
        *sum = (
            sum.0 + position * as_float(row.impressions),
            sum.1 + row.impressions,
        );
    }
    weighted
        .into_iter()
        .map(|(day, (placed, impressions))| (day, placed / as_float(impressions)))
        .collect()
}

/// A count as a float for an average.
#[expect(
    clippy::cast_precision_loss,
    reason = "counts of impressions stay far below the 2^52 a float holds exactly"
)]
fn as_float(count: u64) -> f64 {
    count as f64
}

/// A page Bing names for a query, when it is a full web address.
fn page_in(written: &str) -> Option<&str> {
    let page = written.trim();
    let web = page.starts_with("https://") || page.starts_with("http://");
    let plain = page.len() <= LONGEST_ADDRESS && !page.chars().any(char::is_whitespace);
    (web && plain).then_some(page)
}

/// The rows of one query on one day, one per page, the most clicks first. The reference gives the pages of a query in
/// the class of query figures, with the page where the query stands; a row whose page is no web address, or that was
/// shown without a position, is left out.
fn rows_of(query: &str, pages: &[QueryStats], day: Day) -> Vec<SearchRow> {
    let mut summed: BTreeMap<&str, (u64, u64, f64)> = BTreeMap::new();
    for row in pages.iter().filter(|row| row.day() == Some(day)) {
        let (Some(page), Some(position)) = (page_in(&row.query), row.position()) else {
            continue;
        };
        let sum = summed.entry(page).or_default();
        let placed = position * as_float(row.impressions);
        *sum = (sum.0 + row.clicks, sum.1 + row.impressions, sum.2 + placed);
    }
    let mut rows: Vec<SearchRow> = summed
        .into_iter()
        .map(|(page, (clicks, impressions, placed))| SearchRow {
            query: query.to_owned(),
            page: page.to_owned(),
            country: String::new(),
            device: Device::Unknown,
            clicks: clicks.min(impressions),
            impressions,
            position: if impressions == 0 {
                0.0
            } else {
                placed / as_float(impressions)
            },
        })
        .collect();
    rows.sort_by(|one, other| match other.clicks.cmp(&one.clicks) {
        Ordering::Equal => one.page.cmp(&other.page),
        order => order,
    });
    rows
}

#[async_trait]
impl SiteSource for BingSource {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<SourceDescription> {
        Ok(description())
    }

    async fn properties(&self, _: &Call, _: Nothing) -> Answer<Vec<SourceProperty>> {
        self.sites().await
    }

    async fn search_day(&self, _: &Call, ask: SearchDayAsk) -> Answer<SearchDayPage> {
        if ask.search_type != SearchType::Web {
            return Err(not_offered("search types other than the web"));
        }
        let start = start_of(ask.page_token.as_deref())?;
        let site = site_in(&ask.property)?;
        self.day_of(site, ask.day, start).await
    }

    async fn search_totals(&self, _: &Call, ask: SearchTotalsAsk) -> Answer<Vec<SearchTotal>> {
        checked_range(&ask)?;
        if ask.search_type != SearchType::Web {
            return Err(not_offered("search types other than the web"));
        }
        let site = site_in(&ask.property)?;
        if let Some(scope) = scope_of(site) {
            only_whole(&scope, ask.site.as_deref())?;
        }
        self.totals_of(site, ask.first, ask.last).await
    }

    async fn visit_day(&self, _: &Call, _: VisitDayAsk) -> Answer<VisitDayPage> {
        Err(not_offered("visits"))
    }

    async fn inspect(
        &self,
        _: &Call,
        _: InspectAsk,
    ) -> Answer<Result<Inspection, InspectionRefused>> {
        Err(not_offered("inspections"))
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(Account::of(&self.host).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    fn stats(query: &str, clicks: u64, impressions: u64, position: f64) -> QueryStats {
        QueryStats {
            query: query.to_owned(),
            date: "/Date(1771545600000)/".to_owned(),
            clicks,
            impressions,
            avg_impression_position: position,
            avg_click_position: 0.0,
        }
    }

    #[test]
    fn the_top_queries_have_the_most_clicks_then_impressions() {
        let queries = [
            stats("few clicks", 1, 900, 4.0),
            stats("many clicks", 9, 20, 2.0),
            stats("same clicks, more shown", 1, 1_000, 3.0),
            stats("many clicks", 1, 5, 2.0),
            stats(" ", 50, 50, 1.0),
        ];
        let top = top_queries(&queries, 2);
        assert_eq!(top, ["many clicks", "same clicks, more shown"]);
        assert_eq!(distinct(&queries), 3);
    }

    #[test]
    fn the_rows_of_a_query_are_its_pages_of_that_day() {
        let day = Day(date!(2026 - 02 - 20));
        let mut other_day = stats("https://example.com/b", 4, 8, 1.0);
        other_day.date = "/Date(1771459200000)/".to_owned();
        let pages = [
            stats("https://example.com/a", 2, 10, 3.0),
            stats("https://example.com/a", 1, 30, 5.0),
            stats("not a page", 1, 10, 2.0),
            stats("https://example.com/c", 0, 4, -1.0),
            other_day,
        ];
        let rows = rows_of("bikes", &pages, day);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].page, "https://example.com/a");
        assert_eq!((rows[0].clicks, rows[0].impressions), (3, 40));
        assert!((rows[0].position - 4.5).abs() < 1e-9);
        assert_eq!(rows[0].device, Device::Unknown);
    }

    #[test]
    fn a_page_token_is_a_place_in_the_list_this_source_gave() {
        assert_eq!(start_of(None), Ok(0));
        assert_eq!(start_of(Some("queries:40")), Ok(40));
        let refused = start_of(Some("offset:40")).expect_err("refused");
        assert_eq!(refused.code, "unknown_page_token");
    }

    #[test]
    fn a_property_is_a_verified_site_with_a_web_address() {
        let site = |url: &str, verified| Site {
            url: url.to_owned(),
            is_verified: verified,
        };
        let shop = property_of(&site("https://www.example.com", true)).expect("a property");
        assert_eq!(shop.id, "https://www.example.com");
        assert_eq!(shop.scope.value, "https://www.example.com/");
        assert_eq!(property_of(&site("https://example.org/", false)), None);
        assert_eq!(property_of(&site("example.org", true)), None);
        assert!(site_in("../GetUserSites").is_err());
    }
}
