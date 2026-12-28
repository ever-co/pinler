// SPDX-License-Identifier: Apache-2.0
//! A source of the customer's own data made from a file, for tests and the demo.
//!
//! Every day the source keeps gives the rows of the file, each scaled by a factor of the day, so a long range has
//! numbers that move. A test can replace the rows of a day, cut a day, drop a day the source no longer gives, move
//! today, refuse the account or make the source busy. A copy shares the same state. The plugin `site-source-fake` offers
//! it to a running server, the demo among them.

mod fixture;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_plugin_api::plugin::not_offered;

pub use self::fixture::{Fixture, Hidden, Inspected};
use crate::{
    DataKind, Day, InspectAsk, Inspection, InspectionRefused, ScopeKind, SearchDayAsk,
    SearchDayPage, SearchRow, SearchTotal, SearchTotalsAsk, SearchType, SiteSource,
    SourceDescription, SourceProperty, VisitDayAsk, VisitDayPage, VisitRow, account_refused,
    checked_range, only_whole, site_not_supported, unknown_page_token,
};

/// The file of the built-in fake.
pub const SAMPLE: &str = include_str!("../../fixtures/site.json");

struct State {
    fixture: Fixture,
    today: Day,
    search: BTreeMap<(Day, SearchType), Vec<SearchRow>>,
    visits: BTreeMap<Day, Vec<VisitRow>>,
    dropped: BTreeSet<Day>,
    cut: BTreeSet<Day>,
    refused: Option<String>,
    busy: bool,
    asked: Vec<String>,
}

/// The fake source. A copy shares the same state.
#[derive(Clone)]
pub struct FakeSource(Arc<Mutex<State>>);

impl FakeSource {
    /// The fake a file describes.
    ///
    /// # Errors
    ///
    /// When the file is no description of a fake source, or contradicts itself.
    pub fn from_file(text: &str) -> Result<Self, String> {
        let fixture = Fixture::from_file(text)?;
        let state = State {
            today: fixture.today,
            fixture,
            search: BTreeMap::new(),
            visits: BTreeMap::new(),
            dropped: BTreeSet::new(),
            cut: BTreeSet::new(),
            refused: None,
            busy: false,
            asked: Vec::new(),
        };
        Ok(Self(Arc::new(Mutex::new(state))))
    }

    /// The built-in fake.
    ///
    /// # Errors
    ///
    /// Never for the file of this crate, which its tests show.
    pub fn sample() -> Result<Self, String> {
        Self::from_file(SAMPLE)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The day the source counts as today.
    #[must_use]
    pub fn today(&self) -> Day {
        self.state().today
    }

    /// Moves today. The source gives the days before it.
    pub fn set_today(&self, today: Day) {
        self.state().today = today;
    }

    /// The rows the source gives for a day and search type from now on.
    pub fn set_search_rows(&self, day: Day, search_type: SearchType, rows: Vec<SearchRow>) {
        self.state().search.insert((day, search_type), rows);
    }

    /// The visit rows the source gives for a day from now on.
    pub fn set_visit_rows(&self, day: Day, rows: Vec<VisitRow>) {
        self.state().visits.insert(day, rows);
    }

    /// The source no longer gives this day.
    pub fn drop_day(&self, day: Day) {
        self.state().dropped.insert(day);
    }

    /// The source stops this day at its row limit.
    pub fn cut_day(&self, day: Day) {
        self.state().cut.insert(day);
    }

    /// The service refuses the account with this sentence, or accepts it again with nothing.
    pub fn refuse(&self, sentence: Option<&str>) {
        self.state().refused = sentence.map(str::to_owned);
    }

    /// The service is busy, or not any more.
    pub fn set_busy(&self, busy: bool) {
        self.state().busy = busy;
    }

    /// What the index says of a page from now on.
    pub fn set_inspection(&self, address: &str, inspection: Inspection) {
        let mut state = self.state();
        let known = &mut state.fixture.inspections;
        known.retain(|one| one.address != address);
        known.push(Inspected {
            address: address.to_owned(),
            inspection,
        });
    }

    /// What was asked, one line each: the operation, the day or address, the search type.
    #[must_use]
    pub fn asked(&self) -> Vec<String> {
        self.state().asked.clone()
    }

    /// What the file says.
    #[must_use]
    pub fn fixture(&self) -> Fixture {
        self.state().fixture.clone()
    }

    fn answerable(&self, line: String) -> Answer<()> {
        let mut state = self.state();
        state.asked.push(line);
        if let Some(sentence) = &state.refused {
            return Err(account_refused(sentence));
        }
        if state.busy {
            return Err(CallError::retry("busy", "the made-up service is busy").wait(60));
        }
        Ok(())
    }

    fn known_property(&self, property: &str) -> Answer<SourceProperty> {
        let state = self.state();
        let found = state
            .fixture
            .properties
            .iter()
            .find(|one| one.id == property);
        let unknown =
            || CallError::permanent("unknown_property", format!("no property {property}"));
        found.cloned().ok_or_else(unknown)
    }

    fn gives(&self, kind: DataKind) -> Answer<()> {
        let gives = self.state().fixture.description.gives.contains(&kind);
        if gives {
            return Ok(());
        }
        Err(not_offered(&format!("{kind:?}")))
    }

    /// Whether the source gives the day, and whether it is settled.
    fn day_state(&self, day: Day) -> (bool, bool) {
        let state = self.state();
        let age = day.days_to(state.today);
        let keeps = i64::from(state.fixture.description.keeps_days);
        let corrects = i64::from(state.fixture.description.corrects_days);
        let kept = (1..=keeps).contains(&age) && !state.dropped.contains(&day);
        (kept, age > corrects)
    }

    fn day_search_rows(&self, day: Day, search_type: SearchType) -> Vec<SearchRow> {
        let (kept, _) = self.day_state(day);
        if !kept {
            return Vec::new();
        }
        let state = self.state();
        let fixture = &state.fixture;
        if !fixture.description.search_types.contains(&search_type) {
            return Vec::new();
        }
        let set = state.search.get(&(day, search_type)).cloned();
        set.unwrap_or_else(|| fixture::search_rows(fixture, day, search_type))
    }

    fn day_visit_rows(&self, day: Day) -> Vec<VisitRow> {
        let (kept, _) = self.day_state(day);
        if !kept {
            return Vec::new();
        }
        let state = self.state();
        let set = state.visits.get(&day).cloned();
        set.unwrap_or_else(|| fixture::visit_rows(&state.fixture, day))
    }

    fn page_size(&self) -> usize {
        self.state().fixture.page_size
    }
}

impl std::fmt::Debug for FakeSource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "FakeSource({})", self.today())
    }
}

/// The rows of one page, and the token of the next.
fn one_page<T: Clone>(
    rows: &[T],
    token: Option<&str>,
    size: usize,
) -> Answer<(Vec<T>, Option<String>)> {
    let start = match token {
        None => 0,
        Some(token) => {
            let offset = token
                .strip_prefix("rows:")
                .and_then(|rest| rest.parse::<usize>().ok());
            let given = offset.filter(|offset| *offset > 0 && *offset < rows.len());
            given.ok_or_else(|| unknown_page_token(token))?
        }
    };
    let end = rows.len().min(start + size);
    let next = (end < rows.len()).then(|| format!("rows:{end}"));
    Ok((rows[start..end].to_vec(), next))
}

fn host_of(address: &str) -> Option<&str> {
    let rest = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"))?;
    let end = rest.find(['/', ':', '?', '#']).unwrap_or(rest.len());
    Some(&rest[..end])
}

fn is_below(address: &str, site: &str) -> bool {
    let host = host_of(address).unwrap_or_default();
    host == site || host.ends_with(&format!(".{site}"))
}

fn covers(property: &SourceProperty, address: &str) -> bool {
    let value = property.scope.value.as_str();
    match property.scope.kind {
        ScopeKind::Prefix => address.starts_with(value),
        ScopeKind::Domain | ScopeKind::Site => is_below(address, value),
    }
}

#[async_trait]
impl SiteSource for FakeSource {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<SourceDescription> {
        Ok(self.state().fixture.description.clone())
    }

    async fn properties(&self, _: &Call, _: Nothing) -> Answer<Vec<SourceProperty>> {
        self.answerable("properties".to_owned())?;
        Ok(self.state().fixture.properties.clone())
    }

    async fn search_day(&self, _: &Call, ask: SearchDayAsk) -> Answer<SearchDayPage> {
        self.gives(DataKind::Search)?;
        let line = format!("search-day {} {}", ask.day, ask.search_type.as_str());
        self.answerable(line)?;
        self.known_property(&ask.property)?;
        let rows = self.day_search_rows(ask.day, ask.search_type);
        let (rows, next) = one_page(&rows, ask.page_token.as_deref(), self.page_size())?;
        let (_, settled) = self.day_state(ask.day);
        let cut = self.state().cut.contains(&ask.day);
        Ok(SearchDayPage {
            rows,
            next,
            cut,
            settled,
        })
    }

    async fn search_totals(&self, _: &Call, ask: SearchTotalsAsk) -> Answer<Vec<SearchTotal>> {
        self.gives(DataKind::Search)?;
        let line = format!(
            "search-totals {} {} {}",
            ask.first,
            ask.last,
            ask.search_type.as_str()
        );
        self.answerable(line)?;
        let property = self.known_property(&ask.property)?;
        let days = checked_range(&ask)?;
        // The site when it is only a part of the property.
        let part = ask.site.filter(|site| !property.scope.is_of_site(site));
        if let Some(site) = part
            .as_deref()
            .filter(|site| !property.scope.covers_site(site))
        {
            return Err(site_not_supported(&property.id, site));
        }
        let mut totals = Vec::new();
        for offset in 0..days {
            let day = ask.first.plus(offset);
            let mut rows = self.day_search_rows(day, ask.search_type);
            if let Some(site) = &part {
                rows.retain(|row| is_below(&row.page, site));
            }
            let (_, settled) = self.day_state(day);
            let fixture = self.fixture();
            totals.extend(fixture::search_totals(&fixture, &rows, day, settled));
        }
        Ok(totals)
    }

    async fn visit_day(&self, _: &Call, ask: VisitDayAsk) -> Answer<VisitDayPage> {
        self.gives(DataKind::Visits)?;
        self.answerable(format!("visit-day {}", ask.day))?;
        let property = self.known_property(&ask.property)?;
        // Its rows name a page by its path, so nothing says which host of a domain it is of.
        only_whole(&property.scope, ask.site.as_deref())?;
        let rows = self.day_visit_rows(ask.day);
        let (rows, next) = one_page(&rows, ask.page_token.as_deref(), self.page_size())?;
        let (_, settled) = self.day_state(ask.day);
        let cut = self.state().cut.contains(&ask.day);
        Ok(VisitDayPage {
            rows,
            next,
            cut,
            settled,
        })
    }

    async fn inspect(
        &self,
        _: &Call,
        ask: InspectAsk,
    ) -> Answer<Result<Inspection, InspectionRefused>> {
        self.gives(DataKind::Index)?;
        self.answerable(format!("inspect {}", ask.address))?;
        let property = self.known_property(&ask.property)?;
        if !covers(&property, &ask.address) {
            let sentence = format!(
                "The connected property {} does not cover {}.",
                property.id, ask.address
            );
            return Ok(Err(InspectionRefused {
                sentence,
                retry: false,
            }));
        }
        let state = self.state();
        let known = state.fixture.inspections.iter();
        let mut known = known.filter(|one| one.address == ask.address);
        let found = known.next().map(|one| one.inspection.clone());
        let unknown = Inspection {
            indexed: false,
            verdict: "NEUTRAL".to_owned(),
            coverage: Some("Unknown to the index".to_owned()),
            last_crawl_at: None,
            report_link: None,
        };
        Ok(Ok(found.unwrap_or(unknown)))
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_follow_each_other_and_a_strange_token_is_refused() {
        let rows = [1, 2, 3, 4, 5];
        let (first, next) = one_page(&rows, None, 2).expect("a page");
        assert_eq!((first, next.as_deref()), (vec![1, 2], Some("rows:2")));
        let (last, next) = one_page(&rows, Some("rows:4"), 2).expect("a page");
        assert_eq!((last, next), (vec![5], None));
        for token in ["rows:0", "rows:5", "rows:x", "start"] {
            let refused = one_page(&rows, Some(token), 2).expect_err("refused");
            assert_eq!(refused.code, "unknown_page_token", "{token}");
        }
    }

    #[test]
    fn a_property_covers_its_hosts_or_its_prefix() {
        let fake = FakeSource::sample().expect("the sample");
        let properties = fake.fixture().properties;
        let (domain, prefix) = (&properties[0], &properties[1]);
        assert!(covers(domain, "https://www.example.com/a"));
        assert!(covers(domain, "https://example.com:8443/"));
        assert!(!covers(domain, "https://notexample.com/"));
        assert!(covers(prefix, "https://shop.example.org/en/shoes"));
        assert!(!covers(prefix, "https://shop.example.org/de/shoes"));
    }
}
