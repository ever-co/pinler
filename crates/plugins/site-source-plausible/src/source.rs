// SPDX-License-Identifier: Apache-2.0
//! The source over one account: the sites it reads and the visits of a day.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::{Verified, not_offered};
use ever_pinler_site_source_api::{
    ACCOUNT_REFUSED, DataKind, Day, InspectAsk, Inspection, InspectionRefused, LONGEST_ADDRESS,
    Measure, PropertyScope, ScopeKind, SearchDayAsk, SearchDayPage, SearchTotal, SearchTotalsAsk,
    SiteSource, SourceDescription, SourceProperty, VisitDayAsk, VisitDayPage, VisitRow, only_whole,
    unknown_page_token,
};
use serde_json::{Value, json};

use crate::wire::{Account, QueryAnswer, QueryRow, Site, SitesPage, read, send};

/// Rows per page of the visits of a day; Plausible's own default.
pub const VISITS_PAGE: u64 = 10_000;
/// The most pages of sites that are read, a hundred each.
const MOST_SITE_PAGES: usize = 100;
/// How far back Plausible gives visits: all of them, as long as the site is there.
const KEEPS_DAYS: u32 = 3_650;
/// A day is over everywhere on the second day after it, so Plausible does not change it after that.
const CORRECTS_DAYS: u32 = 2;
/// What a page token of this source starts with.
const TOKEN: &str = "offset:";

/// The source of one account.
#[derive(Clone)]
pub struct PlausibleSource {
    host: HostHandle,
    page: u64,
}

impl PlausibleSource {
    /// The source with the account and the client of this handle.
    #[must_use]
    pub fn new(host: HostHandle) -> Self {
        Self {
            host,
            page: VISITS_PAGE,
        }
    }

    /// The same source with pages of this many rows, so a test sees several pages of a day.
    #[must_use]
    pub fn with_page(mut self, rows: u64) -> Self {
        self.page = rows;
        self
    }

    /// Whether Plausible takes the saved key, with how many sites it reads.
    pub(crate) async fn verify(&self) -> Answer<Verified> {
        match self.sites().await {
            Ok(sites) => {
                let note = format!("The key reads {} sites at Plausible.", sites.len());
                Ok(Verified::Works { note: Some(note) })
            }
            Err(error) if error.code == ACCOUNT_REFUSED => {
                let sentence = error.person.unwrap_or(error.log);
                Ok(Verified::Refused { sentence })
            }
            Err(error) => Err(error),
        }
    }

    /// Every site the key reads, each once.
    async fn sites(&self) -> Answer<Vec<SourceProperty>> {
        let account = Account::of(&self.host)?;
        let mut properties = Vec::new();
        let mut seen = BTreeSet::new();
        let mut after: Option<String> = None;
        for _ in 0..MOST_SITE_PAGES {
            let request = account.sites(after.as_deref())?;
            let page: SitesPage = read(&send(&self.host, request).await?)?;
            let found = page.sites.iter().filter_map(property_of);
            properties.extend(found.filter(|property| seen.insert(property.id.clone())));
            let more = !page.sites.is_empty();
            let Some(next) = page.meta.after.filter(|_| more) else {
                break;
            };
            after = Some(next);
        }
        Ok(properties)
    }

    /// The day this source counts as today.
    fn today(&self) -> Day {
        Day(self.host.now().date())
    }
}

/// What Plausible gives.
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
        measures: vec![Measure::Sessions, Measure::Users],
        source_hosts: true,
    }
}

/// A site covers its host with or without `www.`.
fn scope_of(domain: &str) -> PropertyScope {
    PropertyScope {
        kind: ScopeKind::Site,
        value: domain.to_lowercase(),
    }
}

/// A site as a property: its domain is its id.
fn property_of(site: &Site) -> Option<SourceProperty> {
    let domain = site.domain.trim();
    let scope = scope_of(domain);
    scope.is_well_made().then(|| SourceProperty {
        id: domain.to_owned(),
        label: domain.to_owned(),
        scope,
    })
}

/// Where a page of the visits of a day starts.
fn offset_of(token: Option<&str>) -> Answer<u64> {
    let Some(token) = token else {
        return Ok(0);
    };
    let offset = token.strip_prefix(TOKEN).and_then(|rest| rest.parse().ok());
    offset
        .filter(|offset| *offset > 0)
        .ok_or_else(|| unknown_page_token(token))
}

/// The question of the visits of one day: by entry page, channel and referrer, the most visits first, in an order
/// that stays the same from page to page.
fn visits_question(site: &str, day: Day, offset: u64, rows: u64) -> Value {
    let day = day.to_string();
    json!({
        "site_id": site,
        "metrics": ["visits", "visitors"],
        "date_range": [day, day],
        "dimensions": ["visit:entry_page", "visit:channel", "visit:referrer"],
        "order_by": [
            ["visits", "desc"],
            ["visit:entry_page", "asc"],
            ["visit:channel", "asc"],
            ["visit:referrer", "asc"],
        ],
        "pagination": { "limit": rows, "offset": offset },
    })
}

/// The host of a referrer as Plausible writes it, without a scheme or `www.` and perhaps with a path. Nothing for a
/// visit without a referrer, which Plausible writes `Direct / None`.
#[must_use]
pub fn referrer_host(referrer: &str) -> Option<String> {
    let lower = referrer.trim().to_lowercase();
    let rest = lower
        .split_once("://")
        .map_or(lower.as_str(), |(_, rest)| rest);
    let end = rest.find(['/', '?', '#', ':']).unwrap_or(rest.len());
    let host = rest[..end].trim_start_matches("www.");
    let letters = host
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-');
    let named = letters && host.contains('.') && !host.starts_with('.');
    named.then(|| host.to_owned())
}

/// A row of the answer as a visit row, when its entry page is a path.
fn visit_row(row: &QueryRow) -> Option<VisitRow> {
    let text = |at: usize| {
        row.dimensions
            .get(at)
            .and_then(Value::as_str)
            .map(str::trim)
    };
    let count = |at: usize| row.metrics.get(at).and_then(Value::as_u64);
    let page = text(0)?;
    let path = page.starts_with('/') && page.len() <= LONGEST_ADDRESS;
    if !path {
        return None;
    }
    let channel = text(1).filter(|words| !words.is_empty());
    Some(VisitRow {
        page: page.to_owned(),
        channel: channel.map(str::to_owned),
        source: text(2).and_then(referrer_host),
        sessions: count(0),
        users: count(1),
        key_events: None,
        revenue: None,
    })
}

/// A measure of two rows that are one now.
fn added(first: Option<u64>, second: Option<u64>) -> Option<u64> {
    match (first, second) {
        (None, None) => None,
        (first, second) => Some(first.unwrap_or(0).saturating_add(second.unwrap_or(0))),
    }
}

/// The rows of a page with one row for each entry page, channel and host: referrers of one host are one source.
fn merged(rows: impl IntoIterator<Item = VisitRow>) -> Vec<VisitRow> {
    let mut kept: Vec<VisitRow> = Vec::new();
    let mut places: BTreeMap<(String, Option<String>, Option<String>), usize> = BTreeMap::new();
    for row in rows {
        let key = (row.page.clone(), row.channel.clone(), row.source.clone());
        if let Some(place) = places.get(&key).copied() {
            let into = &mut kept[place];
            into.sessions = added(into.sessions, row.sessions);
            into.users = added(into.users, row.users);
            continue;
        }
        places.insert(key, kept.len());
        kept.push(row);
    }
    kept
}

#[async_trait]
impl SiteSource for PlausibleSource {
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

    async fn visit_day(&self, _: &Call, ask: VisitDayAsk) -> Answer<VisitDayPage> {
        let offset = offset_of(ask.page_token.as_deref())?;
        only_whole(&scope_of(&ask.property), ask.site.as_deref())?;
        let account = Account::of(&self.host)?;
        let question = visits_question(&ask.property, ask.day, offset, self.page);
        let request = account.query(&question)?;
        let answer: QueryAnswer = read(&send(&self.host, request).await?)?;
        let given = u64::try_from(answer.results.len()).unwrap_or(u64::MAX);
        let next = (given >= self.page).then(|| format!("{TOKEN}{}", offset + given));
        let rows = merged(answer.results.iter().filter_map(visit_row));
        Ok(VisitDayPage {
            rows,
            next,
            cut: false,
            settled: ask.day < self.today().minus(1),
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
    fn the_host_of_a_referrer_is_where_a_visit_came_from() {
        let cases = [
            ("chatgpt.com/", Some("chatgpt.com")),
            ("news.example.org/item?id=4", Some("news.example.org")),
            ("https://WWW.Example.net:8080/a", Some("example.net")),
            ("Direct / None", None),
            ("", None),
            ("android-app", None),
        ];
        for (referrer, host) in cases {
            assert_eq!(referrer_host(referrer).as_deref(), host, "{referrer}");
        }
    }

    #[test]
    fn referrers_of_one_host_become_one_row() {
        let row = |source: &str, visits| VisitRow {
            page: "/pricing".to_owned(),
            channel: Some("Referral".to_owned()),
            source: Some(source.to_owned()),
            sessions: Some(visits),
            users: Some(visits),
            key_events: None,
            revenue: None,
        };
        let rows = merged([
            row("news.example.org", 3),
            row("blog.example.net", 2),
            row("news.example.org", 4),
        ]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].sessions, Some(7));
        assert_eq!(rows[1].source.as_deref(), Some("blog.example.net"));
    }

    #[test]
    fn a_page_token_is_one_this_source_gave() {
        assert_eq!(offset_of(None), Ok(0));
        assert_eq!(offset_of(Some("offset:20000")), Ok(20_000));
        for wrong in ["offset:0", "offset:-1", "20000", "made-up token"] {
            let refused = offset_of(Some(wrong)).expect_err("refused");
            assert_eq!(refused.code, "unknown_page_token", "{wrong}");
        }
    }
}
