// SPDX-License-Identifier: Apache-2.0
//! The source over one account: the websites it reads and the visits of a day.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::{Verified, not_offered};
use ever_pinler_site_source_api::{
    ACCOUNT_REFUSED, DataKind, Day, InspectAsk, Inspection, InspectionRefused, LONGEST_ADDRESS,
    Measure, PropertyScope, ScopeKind, SearchDayAsk, SearchDayPage, SearchTotal, SearchTotalsAsk,
    SiteSource, SourceDescription, SourceProperty, VisitDayAsk, VisitDayPage, VisitRow,
    account_refused, unknown_page_token,
};

use crate::wire::{
    Account, KEY_REFUSED, NOT_LET_IN, Ranked, RankedRow, SITE_GONE, WEBSITES_PAGE, Website,
    WebsitesPage, read, send,
};

/// The most entry pages of one day, and of the visits from one domain; a day with this many is cut.
pub const MOST_ENTRIES: usize = 5_000;
/// The referring domains of a day that are named, the most visits first; the visits of the others stay without a
/// source.
pub const MOST_SOURCES: usize = 10;
/// The most pages of websites that are read.
const MOST_SITE_PAGES: u32 = 20;
/// How far back the first import reads.
const KEEPS_DAYS: u32 = 365;
/// A day is over everywhere on the second day after it, and late visits have come in by then.
const CORRECTS_DAYS: u32 = 2;

/// The source of one account.
#[derive(Clone)]
pub struct UmamiSource {
    host: HostHandle,
}

/// A refusal of the list of websites, which only a key Umami does not know gets.
fn key_refused(error: CallError) -> CallError {
    if error.code == NOT_LET_IN {
        return account_refused(KEY_REFUSED);
    }
    error
}

impl UmamiSource {
    /// The source with the account and the client of this handle.
    #[must_use]
    pub fn new(host: HostHandle) -> Self {
        Self { host }
    }

    /// Whether Umami takes the saved key, with how many sites it reads.
    pub(crate) async fn verify(&self) -> Answer<Verified> {
        match self.sites().await {
            Ok(sites) => {
                let note = format!("The key reads {} sites at Umami.", sites.len());
                Ok(Verified::Works { note: Some(note) })
            }
            Err(error) if error.code == ACCOUNT_REFUSED => {
                let sentence = error.person.unwrap_or(error.log);
                Ok(Verified::Refused { sentence })
            }
            Err(error) => Err(error),
        }
    }

    /// Every website the key reads, each once.
    async fn sites(&self) -> Answer<Vec<SourceProperty>> {
        let account = Account::of(&self.host)?;
        let mut properties = Vec::new();
        let mut seen = BTreeSet::new();
        let mut listed = 0_usize;
        for page in 1..=MOST_SITE_PAGES {
            let request = account.websites(page)?;
            let body = send(&self.host, request).await.map_err(key_refused)?;
            let answer: WebsitesPage = read(&body)?;
            listed += answer.data.len();
            let found = answer.data.iter().filter_map(property_of);
            properties.extend(found.filter(|property| seen.insert(property.id.clone())));
            let short = answer.data.len() < WEBSITES_PAGE;
            let all = answer
                .count
                .is_some_and(|count| usize::try_from(count).is_ok_and(|count| count <= listed));
            if short || all {
                break;
            }
        }
        Ok(properties)
    }

    /// The ranked figures of a website on one day.
    async fn ranked(
        &self,
        account: &Account,
        website: &str,
        kind: Ranked,
        day: Day,
        referrer: Option<&str>,
    ) -> Answer<Vec<RankedRow>> {
        let limit = match kind {
            Ranked::Entry => MOST_ENTRIES,
            Ranked::Referrer => MOST_SOURCES,
        };
        let request = account.ranked(website, kind, day, limit, referrer)?;
        read(&send(&self.host, request).await?)
    }

    /// The visits of a website on one day: those of each named domain by entry page, then the rest of each entry page
    /// without a source.
    async fn day_of(&self, website: &str, day: Day) -> Answer<VisitDayPage> {
        let account = Account::of(&self.host)?;
        let entries = self
            .ranked(&account, website, Ranked::Entry, day, None)
            .await?;
        let mut cut = entries.len() >= MOST_ENTRIES;
        let referrers = self
            .ranked(&account, website, Ranked::Referrer, day, None)
            .await?;
        let mut sent: BTreeMap<(String, Option<String>), u64> = BTreeMap::new();
        let mut named: BTreeMap<String, u64> = BTreeMap::new();
        for (domain, source) in referrers.iter().filter_map(referrer_of) {
            let from = self
                .ranked(&account, website, Ranked::Entry, day, Some(&domain))
                .await?;
            cut = cut || from.len() >= MOST_ENTRIES;
            for (page, visits) in from.iter().filter_map(entry_of) {
                add(&mut named, page.clone(), visits);
                add(&mut sent, (page, Some(source.clone())), visits);
            }
        }
        for (page, visits) in entries.iter().filter_map(entry_of) {
            let from_named = named.get(&page).copied().unwrap_or_default();
            let rest = visits.saturating_sub(from_named);
            if rest > 0 {
                add(&mut sent, (page, None), rest);
            }
        }
        Ok(VisitDayPage {
            rows: rows_of(sent),
            next: None,
            cut,
            settled: day < self.today().minus(1),
        })
    }

    /// Why Umami did not let the key in for a website: the key is refused when the list of websites refuses it too,
    /// and the website is gone for the key otherwise.
    async fn not_let_in(&self) -> CallError {
        match self.sites().await {
            Ok(_) => {
                let log = "Umami no longer lets the key read the website";
                CallError::permanent("unknown_property", log).person(SITE_GONE)
            }
            Err(error) => error,
        }
    }

    /// The day this source counts as today.
    fn today(&self) -> Day {
        Day(self.host.now().date())
    }
}

/// What Umami gives.
fn description() -> SourceDescription {
    SourceDescription {
        gives: vec![DataKind::Visits],
        engine: None,
        search_types: Vec::new(),
        keeps_days: KEEPS_DAYS,
        corrects_days: CORRECTS_DAYS,
        rows_per_day: u32::try_from(MOST_ENTRIES).ok(),
        inspections_per_day: None,
        inspections_per_minute: None,
        measures: vec![Measure::Sessions],
        source_hosts: true,
    }
}

/// Whether a text is the id Umami gives a website, so it can stand in an address.
fn is_website_id(id: &str) -> bool {
    let shaped = |(at, byte): (usize, u8)| match at {
        8 | 13 | 18 | 23 => byte == b'-',
        _ => byte.is_ascii_hexdigit(),
    };
    id.len() == 36 && id.bytes().enumerate().all(shaped)
}

/// The website of a property this source gave.
fn website_in(property: &str) -> Answer<&str> {
    if is_website_id(property) {
        return Ok(property);
    }
    let log = format!("{property:?} is no website at Umami");
    Err(CallError::permanent("unknown_property", log))
}

/// A website of the list as a property, when it has the host of a site.
fn property_of(website: &Website) -> Option<SourceProperty> {
    let domain = website.domain.as_deref()?.trim().to_lowercase();
    let scope = PropertyScope {
        kind: ScopeKind::Site,
        value: domain,
    };
    if !is_website_id(&website.id) || !scope.is_well_made() {
        return None;
    }
    let name = website.name.trim();
    let label = if name.is_empty() {
        scope.value.as_str()
    } else {
        name
    };
    Some(SourceProperty {
        id: website.id.clone(),
        label: label.to_owned(),
        scope,
    })
}

/// The host of a referring domain as Umami writes it, without `www.`; nothing for a text that is no host.
#[must_use]
pub fn referring_host(domain: &str) -> Option<String> {
    let lower = domain.trim().to_lowercase();
    let host = lower.split(':').next().unwrap_or_default();
    let host = host.trim_start_matches("www.");
    let letters = host
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-');
    let named = letters && host.contains('.') && !host.starts_with('.');
    named.then(|| host.to_owned())
}

/// A referring domain of the answer, as Umami wrote it for the filter and as the host of the source.
fn referrer_of(row: &RankedRow) -> Option<(String, String)> {
    let written = row.name.as_deref()?.trim();
    let host = referring_host(written)?;
    Some((written.to_owned(), host))
}

/// An entry page of the answer with its visits, when it is a path and was visited.
fn entry_of(row: &RankedRow) -> Option<(String, u64)> {
    let page = row.name.as_deref()?.trim();
    let path = page.starts_with('/') && page.len() <= LONGEST_ADDRESS;
    let visits = row.visits().filter(|visits| *visits > 0)?;
    path.then(|| (page.to_owned(), visits))
}

/// Adds visits to what a key holds already.
fn add<K: Ord>(sums: &mut BTreeMap<K, u64>, key: K, visits: u64) {
    let sum = sums.entry(key).or_default();
    *sum = sum.saturating_add(visits);
}

/// The rows of the summed visits, the most visits first.
fn rows_of(sent: BTreeMap<(String, Option<String>), u64>) -> Vec<VisitRow> {
    let mut rows: Vec<VisitRow> = sent
        .into_iter()
        .map(|((page, source), visits)| VisitRow {
            page,
            channel: None,
            source,
            sessions: Some(visits),
            users: None,
            key_events: None,
            revenue: None,
        })
        .collect();
    rows.sort_by_key(|row| Reverse(row.sessions));
    rows
}

#[async_trait]
impl SiteSource for UmamiSource {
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
        if let Some(token) = ask.page_token.as_deref() {
            return Err(unknown_page_token(token));
        }
        // A website of Umami is one site with all its hosts, so it is never asked for a part of its visits.
        let website = website_in(&ask.property)?;
        match self.day_of(website, ask.day).await {
            Err(error) if error.code == NOT_LET_IN => Err(self.not_let_in().await),
            answered => answered,
        }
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
    fn the_host_of_a_referring_domain_is_where_a_visit_came_from() {
        let cases = [
            ("www.google.com", Some("google.com")),
            ("chatgpt.com", Some("chatgpt.com")),
            ("News.Example.org:443", Some("news.example.org")),
            ("localhost", None),
            ("", None),
        ];
        for (domain, host) in cases {
            assert_eq!(referring_host(domain).as_deref(), host, "{domain}");
        }
    }

    #[test]
    fn a_property_is_the_id_umami_gives_a_website() {
        let id = "0b5d1f0e-8a52-4c1e-9a43-6f1e2c3d4b5a";
        assert_eq!(website_in(id), Ok(id));
        for wrong in [
            "example.com",
            "0b5d1f0e-8a52-4c1e-9a43-6f1e2c3d4b5",
            "0b5d1f0e/8a52-4c1e-9a43-6f1e2c3d4b5a",
            "../websites-8a52-4c1e-9a43-6f1e2c3d",
        ] {
            let refused = website_in(wrong).expect_err("refused");
            assert_eq!(refused.code, "unknown_property", "{wrong}");
        }
    }

    #[test]
    fn the_visits_of_an_entry_page_are_split_by_where_they_came_from() {
        let mut sent = BTreeMap::new();
        add(
            &mut sent,
            ("/".to_owned(), Some("google.com".to_owned())),
            3,
        );
        add(
            &mut sent,
            ("/".to_owned(), Some("google.com".to_owned())),
            2,
        );
        add(&mut sent, ("/".to_owned(), None), 9);
        let rows = rows_of(sent);
        let seen: Vec<(Option<&str>, Option<u64>)> = rows
            .iter()
            .map(|row| (row.source.as_deref(), row.sessions))
            .collect();
        assert_eq!(seen, [(None, Some(9)), (Some("google.com"), Some(5))]);
    }
}
