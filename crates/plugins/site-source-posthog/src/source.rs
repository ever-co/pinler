// SPDX-License-Identifier: Apache-2.0
//! The source over one account: the sites of its projects and the visits of a day.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::{Verified, not_offered};
use ever_pinler_site_source_api::{
    ACCOUNT_REFUSED, DataKind, Day, InspectAsk, Inspection, InspectionRefused, LONGEST_ADDRESS,
    Measure, PropertyScope, ScopeKind, SearchDayAsk, SearchDayPage, SearchTotal, SearchTotalsAsk,
    SiteSource, SourceDescription, SourceProperty, VisitDayAsk, VisitDayPage, VisitRow, only_whole,
    unknown_page_token,
};
use serde_json::Value;

use crate::wire::{Account, Project, ProjectsPage, QueryAnswer, read, send};

/// The most rows one query gives; a day with this many is cut.
pub const MOST_ROWS: usize = 50_000;
/// The most pages of projects that are read, a hundred each.
const MOST_PROJECT_PAGES: usize = 20;
/// The most sites of one project.
const MOST_SITES: usize = 20;
/// How far back PostHog keeps events on its smallest plan.
const KEEPS_DAYS: u32 = 365;
/// A day is over everywhere on the second day after it, and late events have come in by then.
const CORRECTS_DAYS: u32 = 2;

/// The source of one account.
#[derive(Clone)]
pub struct PostHogSource {
    host: HostHandle,
}

impl PostHogSource {
    /// The source with the account and the client of this handle.
    #[must_use]
    pub fn new(host: HostHandle) -> Self {
        Self { host }
    }

    /// Whether PostHog takes the saved key, with how many sites it reads.
    pub(crate) async fn verify(&self) -> Answer<Verified> {
        match self.sites().await {
            Ok(sites) => {
                let note = format!("The key reads {} sites at PostHog.", sites.len());
                Ok(Verified::Works { note: Some(note) })
            }
            Err(error) if error.code == ACCOUNT_REFUSED => {
                let sentence = error.person.unwrap_or(error.log);
                Ok(Verified::Refused { sentence })
            }
            Err(error) => Err(error),
        }
    }

    /// Every project the key reads.
    async fn projects(&self, account: &Account) -> Answer<Vec<Project>> {
        let mut projects = Vec::new();
        let mut request = Some(account.projects()?);
        for _ in 0..MOST_PROJECT_PAGES {
            let Some(asked) = request.take() else {
                break;
            };
            let page: ProjectsPage = read(&send(&self.host, asked).await?)?;
            projects.extend(page.results);
            request = page
                .next
                .as_deref()
                .and_then(|next| account.next_projects(next));
        }
        Ok(projects)
    }

    /// Every site of every project, each once.
    async fn sites(&self) -> Answer<Vec<SourceProperty>> {
        let account = Account::of(&self.host)?;
        let mut properties = Vec::new();
        let mut seen = BTreeSet::new();
        for project in self.projects(&account).await? {
            let request = account.query(project.id, &hosts_question())?;
            let answer: QueryAnswer = read(&send(&self.host, request).await?)?;
            let found = answer
                .results
                .iter()
                .filter_map(|row| site_of(&project, row));
            properties.extend(found.filter(|property| seen.insert(property.id.clone())));
        }
        Ok(properties)
    }

    /// The day this source counts as today.
    fn today(&self) -> Day {
        Day(self.host.now().date())
    }
}

/// What PostHog gives.
fn description() -> SourceDescription {
    SourceDescription {
        gives: vec![DataKind::Visits],
        engine: None,
        search_types: Vec::new(),
        keeps_days: KEEPS_DAYS,
        corrects_days: CORRECTS_DAYS,
        rows_per_day: u32::try_from(MOST_ROWS).ok(),
        inspections_per_day: None,
        inspections_per_minute: None,
        measures: vec![Measure::Sessions],
        source_hosts: true,
    }
}

/// The id of a site of a project: the project's number and the host.
#[must_use]
pub fn property_id(project: u64, host: &str) -> String {
    format!("{project}:{host}")
}

/// A site covers its host with or without `www.`.
fn scope_of(host: &str) -> PropertyScope {
    PropertyScope {
        kind: ScopeKind::Site,
        value: host.to_owned(),
    }
}

/// Whether a text is the host of a site, so it can stand in a query between quotes.
fn is_site(host: &str) -> bool {
    scope_of(host).is_well_made()
}

/// The project and the host of a property this source gave.
fn site_in(property: &str) -> Answer<(u64, String)> {
    let found = property.split_once(':').and_then(|(project, host)| {
        let project = project.parse::<u64>().ok()?;
        is_site(host).then(|| (project, host.to_owned()))
    });
    found.ok_or_else(|| {
        let log = format!("{property:?} is no site of a project at PostHog");
        CallError::permanent("unknown_property", log)
    })
}

/// The question of the hosts of a project's page views in the last 30 days, the most viewed first.
fn hosts_question() -> String {
    format!(
        "SELECT properties.$host AS host, count() AS views FROM events WHERE event = '$pageview' AND timestamp >= now() - INTERVAL 30 DAY GROUP BY host ORDER BY views DESC LIMIT {MOST_SITES}"
    )
}

/// A host of the answer as a site of the project, when it is the host of a site and not of a computer of its own.
fn site_of(project: &Project, row: &[Value]) -> Option<SourceProperty> {
    let written = row.first().and_then(Value::as_str)?.trim().to_lowercase();
    let host = written.split(':').next().unwrap_or_default().to_owned();
    if !is_site(&host) {
        return None;
    }
    Some(SourceProperty {
        id: property_id(project.id, &host),
        label: format!("{}: {host}", project.name),
        scope: scope_of(&host),
    })
}

/// The question of the sessions that started on the site on one day, in the project's own time zone: by entry page,
/// channel and referring domain, the most sessions first.
fn visits_question(host: &str, day: Day) -> String {
    let (start, end) = (day, day.next());
    format!(
        "SELECT $entry_pathname, $channel_type, $entry_referring_domain, count() AS sessions FROM sessions WHERE $start_timestamp >= toDateTime('{start} 00:00:00') AND $start_timestamp < toDateTime('{end} 00:00:00') AND domain($entry_current_url) = '{host}' GROUP BY $entry_pathname, $channel_type, $entry_referring_domain ORDER BY sessions DESC, $entry_pathname ASC LIMIT {MOST_ROWS}"
    )
}

/// The host of a referring domain as PostHog writes it; nothing for a visit without one, which PostHog writes
/// `$direct`.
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

/// A row of the answer as a visit row, when its entry page is a path.
fn visit_row(row: &[Value]) -> Option<VisitRow> {
    let text = |at: usize| row.get(at).and_then(Value::as_str).map(str::trim);
    let page = text(0)?;
    let path = page.starts_with('/') && page.len() <= LONGEST_ADDRESS;
    if !path {
        return None;
    }
    let channel = text(1).filter(|words| !words.is_empty());
    Some(VisitRow {
        page: page.to_owned(),
        channel: channel.map(str::to_owned),
        source: text(2).and_then(referring_host),
        sessions: row.get(3).and_then(Value::as_u64),
        users: None,
        key_events: None,
        revenue: None,
    })
}

/// The rows with one row for each entry page, channel and host: `www.` and the bare host are one source.
fn merged(rows: impl IntoIterator<Item = VisitRow>) -> Vec<VisitRow> {
    let mut kept: Vec<VisitRow> = Vec::new();
    let mut places: BTreeMap<(String, Option<String>, Option<String>), usize> = BTreeMap::new();
    for row in rows {
        let key = (row.page.clone(), row.channel.clone(), row.source.clone());
        if let Some(place) = places.get(&key).copied() {
            let into = &mut kept[place];
            into.sessions = match (into.sessions, row.sessions) {
                (None, None) => None,
                (one, two) => Some(one.unwrap_or(0).saturating_add(two.unwrap_or(0))),
            };
            continue;
        }
        places.insert(key, kept.len());
        kept.push(row);
    }
    kept
}

#[async_trait]
impl SiteSource for PostHogSource {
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
        let (project, host) = site_in(&ask.property)?;
        only_whole(&scope_of(&host), ask.site.as_deref())?;
        let account = Account::of(&self.host)?;
        let request = account.query(project, &visits_question(&host, ask.day))?;
        let answer: QueryAnswer = read(&send(&self.host, request).await?)?;
        let cut = answer.results.len() >= MOST_ROWS;
        let rows = merged(
            answer
                .results
                .iter()
                .map(Vec::as_slice)
                .filter_map(visit_row),
        );
        Ok(VisitDayPage {
            rows,
            next: None,
            cut,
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
    fn the_host_of_a_referring_domain_is_where_a_visit_came_from() {
        let cases = [
            ("www.google.com", Some("google.com")),
            ("chatgpt.com", Some("chatgpt.com")),
            ("News.Example.org:443", Some("news.example.org")),
            ("$direct", None),
            ("", None),
        ];
        for (domain, host) in cases {
            assert_eq!(referring_host(domain).as_deref(), host, "{domain}");
        }
    }

    #[test]
    fn a_property_names_a_project_and_the_host_of_a_site() {
        assert_eq!(site_in("7:example.com"), Ok((7, "example.com".to_owned())));
        for wrong in [
            "example.com",
            "x:example.com",
            "7:example.com' OR 1=1",
            "7:Example.com",
        ] {
            let refused = site_in(wrong).expect_err("refused");
            assert_eq!(refused.code, "unknown_property", "{wrong}");
        }
    }

    #[test]
    fn the_question_of_a_day_runs_from_midnight_to_midnight() {
        let day = Day::parse("2026-02-28").expect("a day");
        let question = visits_question("example.com", day);
        assert!(question.contains("toDateTime('2026-02-28 00:00:00')"));
        assert!(question.contains("toDateTime('2026-03-01 00:00:00')"));
        assert!(question.contains("domain($entry_current_url) = 'example.com'"));
    }
}
