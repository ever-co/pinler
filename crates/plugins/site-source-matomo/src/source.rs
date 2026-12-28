// SPDX-License-Identifier: Apache-2.0
//! The source over one account: the sites the token may view and the visits of a day.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::{Verified, not_offered};
use ever_pinler_site_source_api::{
    ACCOUNT_REFUSED, DataKind, Day, InspectAsk, Inspection, InspectionRefused, LONGEST_ADDRESS,
    Measure, Money, PropertyScope, ScopeKind, SearchDayAsk, SearchDayPage, SearchTotal,
    SearchTotalsAsk, SiteSource, SourceDescription, SourceProperty, VisitDayAsk, VisitDayPage,
    VisitRow, unknown_page_token,
};
use url::Url;

use crate::wire::{Account, Site, Visit, ask, micros, whole};

/// Visits per page of the visits log of a day.
pub const VISITS_PAGE: u64 = 500;
/// How far back the visits log goes: as long as the instance keeps it, which is for ever unless a person changes it.
const KEEPS_DAYS: u32 = 3_650;
/// A day is over everywhere on the second day after it, and late visits have come in by then.
const CORRECTS_DAYS: u32 = 2;
/// What a page token of this source starts with.
const TOKEN: &str = "offset:";

/// The source of one account.
#[derive(Clone)]
pub struct MatomoSource {
    host: HostHandle,
    page: u64,
}

/// The entry page, the channel words and the source of a row.
type Key = (String, Option<String>, Option<String>);

/// The visits, goal conversions and revenue of one row.
#[derive(Debug, Default)]
struct Sums {
    visits: u64,
    goals: u64,
    micros: i64,
}

impl MatomoSource {
    /// The source with the account and the client of this handle.
    #[must_use]
    pub fn new(host: HostHandle) -> Self {
        Self {
            host,
            page: VISITS_PAGE,
        }
    }

    /// The same source with pages of this many visits, so a test sees several pages of a day.
    #[must_use]
    pub fn with_page(mut self, visits: u64) -> Self {
        self.page = visits;
        self
    }

    /// Whether Matomo takes the saved token, with how many sites it may view.
    pub(crate) async fn verify(&self) -> Answer<Verified> {
        match self.sites().await {
            Ok(sites) => {
                let note = format!("The token may view {} sites at Matomo.", sites.len());
                Ok(Verified::Works { note: Some(note) })
            }
            Err(error) if error.code == ACCOUNT_REFUSED => {
                let sentence = error.person.unwrap_or(error.log);
                Ok(Verified::Refused { sentence })
            }
            Err(error) => Err(error),
        }
    }

    /// Every site the token may view, each once.
    async fn sites(&self) -> Answer<Vec<SourceProperty>> {
        let account = Account::of(&self.host)?;
        let sites: Vec<Site> = ask(&self.host, account.sites()?).await?;
        let mut seen = BTreeSet::new();
        let properties = sites
            .iter()
            .filter_map(property_of)
            .filter(|property| seen.insert(property.id.clone()))
            .collect();
        Ok(properties)
    }

    /// The currency of a site, for the revenue of its goals and orders.
    async fn currency(&self, account: &Account, site: &str) -> Answer<Option<String>> {
        let found: Site = ask(&self.host, account.site(site)?).await?;
        let code = found.currency.map(|code| code.trim().to_uppercase());
        Ok(code
            .filter(|code| code.len() == 3 && code.bytes().all(|byte| byte.is_ascii_uppercase())))
    }

    /// The day this source counts as today.
    fn today(&self) -> Day {
        Day(self.host.now().date())
    }
}

/// What Matomo gives.
fn description() -> SourceDescription {
    SourceDescription {
        gives: vec![DataKind::Visits],
        engine: None,
        search_types: Vec::new(),
        keeps_days: KEEPS_DAYS,
        corrects_days: CORRECTS_DAYS,
        rows_per_day: None,
        inspections_per_day: None,
        inspections_per_minute: None,
        measures: vec![Measure::Sessions, Measure::KeyEvents, Measure::Revenue],
        source_hosts: true,
    }
}

/// The number of a site this source gave, so it can stand in a question.
fn site_in(property: &str) -> Answer<&str> {
    let number = !property.is_empty()
        && property.len() <= 10
        && property.bytes().all(|byte| byte.is_ascii_digit());
    if number {
        return Ok(property);
    }
    let log = format!("{property:?} is no site at Matomo");
    Err(CallError::permanent("unknown_property", log))
}

/// Where the next page starts.
fn offset_in(token: Option<&str>) -> Answer<u64> {
    let Some(token) = token else {
        return Ok(0);
    };
    let offset = token.strip_prefix(TOKEN).and_then(|rest| rest.parse().ok());
    offset.ok_or_else(|| unknown_page_token(token))
}

/// A site of the list as a property, when its address has the host of a site.
fn property_of(site: &Site) -> Option<SourceProperty> {
    let id = whole(&site.idsite)?.to_string();
    let address = Url::parse(site.main_url.as_deref()?.trim()).ok()?;
    let scope = PropertyScope {
        kind: ScopeKind::Site,
        value: address.host_str()?.to_lowercase(),
    };
    if !scope.is_well_made() {
        return None;
    }
    let name = site.name.trim();
    let label = if name.is_empty() {
        scope.value.as_str()
    } else {
        name
    };
    Some(SourceProperty {
        id,
        label: label.to_owned(),
        scope,
    })
}

/// Matomo's own words for the type of a referrer, which it writes in short in the visits log.
#[must_use]
pub fn channel_words(referrer_type: &str) -> Option<&'static str> {
    let words = match referrer_type.trim() {
        "direct" => "Direct Entry",
        "search" => "Search Engines",
        "website" => "Websites",
        "campaign" => "Campaigns",
        "social" => "Social Networks",
        "ai" => "AI Assistants",
        _ => return None,
    };
    Some(words)
}

/// The host of an address that referred a visit, without `www.`.
#[must_use]
pub fn referring_host(address: &str) -> Option<String> {
    let parsed = Url::parse(address.trim()).ok()?;
    let host = parsed.host_str()?.to_lowercase();
    let host = host.trim_start_matches("www.");
    host.contains('.').then(|| host.to_owned())
}

/// Where a visit came from: the host that referred it, or the name Matomo gives a search engine, a network or an
/// assistant without an address. A direct visit and a campaign have none.
fn source_of(visit: &Visit) -> Option<String> {
    let kind = visit.referrer_type.as_deref().unwrap_or_default();
    if matches!(kind, "direct" | "campaign" | "") {
        return None;
    }
    let from_address = visit.referrer_url.as_deref().and_then(referring_host);
    let named = || {
        let name = visit.referrer_name.as_deref()?.trim().to_lowercase();
        (!name.is_empty()).then_some(name)
    };
    from_address.or_else(named)
}

/// The path of the page a visit started on, when it has one.
fn entry_of(visit: &Visit) -> Option<String> {
    let first = visit
        .action_details
        .iter()
        .find(|action| action.kind == "action")?;
    let address = Url::parse(first.url.as_deref()?.trim()).ok()?;
    let path = address.path();
    (path.starts_with('/') && path.len() <= LONGEST_ADDRESS).then(|| path.to_owned())
}

/// The revenue of a visit's goals and orders, in millionths.
fn revenue_of(visit: &Visit) -> i64 {
    visit
        .action_details
        .iter()
        .filter(|action| matches!(action.kind.as_str(), "goal" | "ecommerceOrder"))
        .filter_map(|action| micros(&action.revenue))
        .fold(0, i64::saturating_add)
}

/// The visits of one page of the log, summed by entry page, channel and source.
fn summed(visits: &[Visit]) -> BTreeMap<Key, Sums> {
    let mut sums: BTreeMap<Key, Sums> = BTreeMap::new();
    for visit in visits {
        let Some(page) = entry_of(visit) else {
            continue;
        };
        let channel = visit.referrer_type.as_deref().and_then(channel_words);
        let key = (page, channel.map(str::to_owned), source_of(visit));
        let sum = sums.entry(key).or_default();
        sum.visits = sum.visits.saturating_add(1);
        let goals = whole(&visit.goal_conversions).unwrap_or_default();
        sum.goals = sum.goals.saturating_add(goals);
        sum.micros = sum.micros.saturating_add(revenue_of(visit));
    }
    sums
}

/// The rows of the summed visits, the most visits first, with the revenue in the site's currency when it has one.
fn rows_of(sums: BTreeMap<Key, Sums>, currency: Option<&str>) -> Vec<VisitRow> {
    let mut rows: Vec<VisitRow> = sums
        .into_iter()
        .map(|((page, channel, source), sum)| {
            let revenue = currency.map(|code| Money {
                micros: sum.micros,
                currency: code.to_owned(),
            });
            VisitRow {
                page,
                channel,
                source,
                sessions: Some(sum.visits),
                users: None,
                key_events: Some(sum.goals),
                revenue,
            }
        })
        .collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.sessions));
    rows
}

#[async_trait]
impl SiteSource for MatomoSource {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<SourceDescription> {
        Ok(description())
    }

    async fn properties(&self, _: &Call, _: Nothing) -> Answer<Vec<SourceProperty>> {
        self.sites().await
    }

    async fn search_day(&self, _: &Call, _: SearchDayAsk) -> Answer<SearchDayPage> {
        Err(not_offered("search rows"))
    }

    async fn search_totals(&self, _: &Call, _: SearchTotalsAsk) -> Answer<Vec<SearchTotal>> {
        Err(not_offered("search totals"))
    }

    async fn visit_day(&self, _: &Call, ask_for: VisitDayAsk) -> Answer<VisitDayPage> {
        let offset = offset_in(ask_for.page_token.as_deref())?;
        // A website of Matomo is one site with all its hosts, so it is never asked for a part of its visits.
        let site = site_in(&ask_for.property)?;
        let account = Account::of(&self.host)?;
        let request = account.visits(site, ask_for.day, offset, self.page)?;
        let visits: Vec<Visit> = ask(&self.host, request).await?;
        let sums = summed(&visits);
        let earned = sums.values().any(|sum| sum.micros != 0);
        let currency = if earned {
            self.currency(&account, site).await?
        } else {
            None
        };
        let given = u64::try_from(visits.len()).unwrap_or(u64::MAX);
        let next = (given >= self.page).then(|| format!("{TOKEN}{}", offset.saturating_add(given)));
        Ok(VisitDayPage {
            rows: rows_of(sums, currency.as_deref()),
            next,
            cut: false,
            settled: ask_for.day < self.today().minus(1),
        })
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
    use super::*;

    #[test]
    fn the_type_of_a_referrer_is_written_in_matomos_words() {
        assert_eq!(channel_words("search"), Some("Search Engines"));
        assert_eq!(channel_words("ai"), Some("AI Assistants"));
        assert_eq!(channel_words("direct"), Some("Direct Entry"));
        assert_eq!(channel_words("unknown"), None);
    }

    #[test]
    fn a_property_is_the_number_of_a_site() {
        assert_eq!(site_in("12"), Ok("12"));
        for wrong in ["", "x1", "1;2", "12345678901"] {
            let refused = site_in(wrong).expect_err("refused");
            assert_eq!(refused.code, "unknown_property", "{wrong}");
        }
    }

    #[test]
    fn a_page_token_is_an_offset_this_source_gave() {
        assert_eq!(offset_in(None), Ok(0));
        assert_eq!(offset_in(Some("offset:500")), Ok(500));
        let refused = offset_in(Some("page:2")).expect_err("refused");
        assert_eq!(refused.code, "unknown_page_token");
    }
}
