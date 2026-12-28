// SPDX-License-Identifier: Apache-2.0
//! `signals` in memory, for whoever watches something through it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_people_api::{CompanyId, company_not_found};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW};
use time::{Date, Duration, OffsetDateTime};

use crate::{
    AskAtCompanies, AskFigures, AskFound, AtCompany, Change, ChangeFound, ChangeWithdrawn,
    DayFigure, Every, FoundSignal, Had, InTwo, KindHere, Needs, NewWatch, OutWhy, SignalId,
    SignalKind, SignalState, StartWatch, StopWatch, ThingFigures, ThingId, Watch, WatchId,
    WatchPrice, WatchState, Watched, WatchedKind, Watches, WhichCompanies, key_in_use,
    kind_does_not_fit, not_set_up, nothing_there, over_limit, price_changed, watch_exists,
    watch_not_found,
};

/// What a project may spend in a month until an owner changes it.
const LIMIT_MICROS: u64 = 5_000_000;

/// The one number the fake reads.
const STARS: &str = "stars";

/// One thing of a watch, with what the looks before found there.
#[derive(Debug, Clone)]
struct Thing {
    id: ThingId,
    /// Its address or its site.
    key: String,
    company: Option<CompanyId>,
    /// Nothing until the first look.
    known: Option<Vec<String>>,
    figures: BTreeMap<Date, f64>,
}

#[derive(Debug, Clone)]
struct Kept {
    workspace: WorkspaceId,
    key: String,
    asked: NewWatch,
    watch: Watch,
    things: Vec<Thing>,
}

#[derive(Debug, Clone)]
struct Found {
    workspace: WorkspaceId,
    project: ProjectId,
    signal: FoundSignal,
}

#[derive(Debug, Clone, Default)]
struct State {
    companies: Vec<(ProjectId, String, CompanyId)>,
    empty: BTreeSet<String>,
    pages: BTreeMap<String, Vec<String>>,
    ads: BTreeMap<String, Vec<String>>,
    stars: BTreeMap<String, f64>,
    money_micros: Option<u64>,
    watches: Vec<Kept>,
    signals: Vec<Found>,
    found: Vec<(WorkspaceId, ChangeFound)>,
    withdrawn: Vec<(WorkspaceId, ChangeWithdrawn)>,
    counted: u64,
}

/// The module without a database and without the web. It knows the pages, ads and stars a test writes down, and looks when
/// a test says so. A copy shares the same watches.
#[derive(Debug, Clone, Default)]
pub struct FakeWatches {
    state: Arc<Mutex<State>>,
}

impl FakeWatches {
    /// Nothing is watched yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A company of a project, with its site.
    pub fn know_company(&self, project: ProjectId, site: &str) -> CompanyId {
        let mut state = self.state();
        let company = CompanyId(state.next());
        state.companies.push((project, site.to_owned(), company));
        company
    }

    /// Nothing is at this address or site.
    pub fn leave_empty(&self, address: &str) {
        self.state().empty.insert(address.to_owned());
    }

    /// These lines stand on this page from now on.
    pub fn write_page(&self, address: &str, lines: &[&str]) {
        self.state().pages.insert(address.to_owned(), owned(lines));
    }

    /// The company with this site has these job ads from now on.
    pub fn post_ads(&self, site: &str, titles: &[&str]) {
        self.state().ads.insert(site.to_owned(), owned(titles));
    }

    /// The repository has so many stars from now on. Nothing: nobody can read it.
    pub fn count_stars(&self, repository: &str, stars: Option<f64>) {
        let mut state = self.state();
        match stars {
            Some(stars) => state.stars.insert(repository.to_owned(), stars),
            None => state.stars.remove(repository),
        };
    }

    /// Connects a service that knows who raised money, for this price a company, in millionths of a US dollar.
    pub fn connect_money(&self, micros: u64) {
        self.state().money_micros = Some(micros);
    }

    /// Lets a watch look at this time.
    pub fn look(&self, watch: WatchId, at: OffsetDateTime) {
        self.state().look(watch, at);
    }

    /// Lets a watch look though it ended, which only a mistake does. It is there to see that the suite notices it.
    pub fn look_even_when_stopped(
        &self,
        workspace: WorkspaceId,
        watch: WatchId,
        at: OffsetDateTime,
    ) {
        let mut state = self.state();
        let is_it = |kept: &&mut Kept| kept.workspace == workspace && kept.watch.id == watch;
        if let Some(kept) = state.watches.iter_mut().find(is_it) {
            let before = std::mem::replace(&mut kept.watch.state, WatchState::Works);
            state.look(watch, at);
            let kept = state.watches.iter_mut().find(is_it);
            kept.expect("a watch").watch.state = before;
        }
    }

    /// Throws a signal out, as a person does it on its page.
    pub fn throw_out(&self, signal: SignalId, why: OutWhy) {
        self.state().throw_out(signal, why);
    }

    /// The events about what was found in this workspace, the oldest first.
    #[must_use]
    pub fn events_found(&self, workspace: WorkspaceId) -> Vec<ChangeFound> {
        of_workspace(&self.state().found, workspace)
    }

    /// The events about what was thrown out in this workspace, the oldest first.
    #[must_use]
    pub fn events_withdrawn(&self, workspace: WorkspaceId) -> Vec<ChangeWithdrawn> {
        of_workspace(&self.state().withdrawn, workspace)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn owned(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| (*line).to_owned()).collect()
}

fn of_workspace<T: Clone>(events: &[(WorkspaceId, T)], workspace: WorkspaceId) -> Vec<T> {
    let own = events.iter().filter(|(of, _)| *of == workspace);
    own.map(|(_, event)| event.clone()).collect()
}

/// The kinds that can be looked for at this thing, the free one first.
fn kinds_of(what: &Watched) -> Vec<SignalKind> {
    match what {
        Watched::Companies(_) => vec![SignalKind::JOB_ADS, SignalKind::MONEY],
        Watched::Page { .. } => vec![SignalKind::PAGE],
        Watched::Repository { .. } => vec![SignalKind::NUMBERS],
        _ => Vec::new(),
    }
}

fn title_of(kind: &SignalKind) -> InTwo {
    let (en, de) = match kind.as_str() {
        "job-ads" => ("Job ads", "Stellenanzeigen"),
        "money" => ("Money and owners", "Geld und Eigentümer"),
        "numbers" => ("Numbers", "Zahlen"),
        _ => ("A page changed", "Eine Seite hat sich geändert"),
    };
    InTwo {
        en: en.to_owned(),
        de: de.to_owned(),
    }
}

/// A watch that could start.
struct Prepared {
    watch: NewWatch,
    /// The addresses or sites, each with its company when the project knows it.
    things: Vec<(String, Option<CompanyId>)>,
    price: WatchPrice,
}

/// What a look found at one thing.
struct News {
    kind: SignalKind,
    sentence: InTwo,
    count: usize,
    change: Option<Change>,
}

fn news_of_page(key: &str, went: Vec<String>, came: Vec<String>) -> News {
    News {
        kind: SignalKind::PAGE,
        sentence: InTwo {
            en: format!("{key} changed."),
            de: format!("{key} hat sich geändert."),
        },
        count: 1,
        change: Some(Change { went, came }),
    }
}

fn news_of_ads(key: &str, came: &[String]) -> News {
    let sentence = match came {
        [title] => InTwo {
            en: format!("{key} has a new job ad: “{title}”."),
            de: format!("{key} hat eine neue Stelle ausgeschrieben: „{title}“."),
        },
        _ => InTwo {
            en: format!("{key} has {} new job ads.", came.len()),
            de: format!("{key} hat {} neue Stellen ausgeschrieben.", came.len()),
        },
    };
    News {
        kind: SignalKind::JOB_ADS,
        sentence,
        count: came.len(),
        change: None,
    }
}

impl State {
    fn next(&mut self) -> uuid::Uuid {
        self.counted += 1;
        CountedIds::nth(0x516_0000 + self.counted)
    }

    fn find(
        &mut self,
        workspace: WorkspaceId,
        project: ProjectId,
        watch: WatchId,
    ) -> Option<&mut Kept> {
        let mut kept = self.watches.iter_mut();
        kept.find(|kept| {
            kept.workspace == workspace && kept.watch.project == project && kept.watch.id == watch
        })
    }

    /// The addresses and sites it looks at, or why it cannot.
    fn things_of(&self, watch: &NewWatch) -> Result<Vec<(String, Option<CompanyId>)>, Problem> {
        let own = || {
            let companies = self.companies.iter();
            companies.filter(|(project, _, _)| *project == watch.project)
        };
        let things = match &watch.what {
            Watched::Companies(WhichCompanies::Sites(sites)) => {
                let known = |site: &String| own().find(|(_, known, _)| known == site);
                let with_id = |site: &String| (site.clone(), known(site).map(|one| one.2));
                sites.iter().map(with_id).collect()
            }
            Watched::Companies(WhichCompanies::These(companies)) => {
                let site_of = |id: &CompanyId| {
                    let company = own().find(|(_, _, company)| company == id);
                    let (_, site, _) = company.ok_or_else(company_not_found)?;
                    Ok((site.clone(), Some(*id)))
                };
                companies.iter().map(site_of).collect::<Result<_, _>>()?
            }
            Watched::Page { address, .. } | Watched::Repository { address } => {
                vec![(address.clone(), None)]
            }
            other => panic!("the fake does not watch {other:?}"),
        };
        match things.iter().find(|(key, _)| self.empty.contains(key)) {
            Some((key, _)) => Err(nothing_there(key)),
            None => Ok(things),
        }
    }

    /// The watch as it would be, or why it cannot be.
    fn prepare(&self, watch: NewWatch) -> Result<Prepared, Problem> {
        let mut watch = watch.check()?;
        let fitting = kinds_of(&watch.what);
        if watch.kinds.is_empty() {
            let free = fitting.first().cloned();
            watch.kinds = free.map(WatchedKind::plain).into_iter().collect();
        }
        for one in &watch.kinds {
            if !fitting.contains(&one.kind) {
                return Err(kind_does_not_fit(&one.kind));
            }
        }
        let things = self.things_of(&watch)?;
        let count = u32::try_from(things.len()).unwrap_or(u32::MAX);
        let mut price = WatchPrice::free(count);
        if watch.kinds.iter().any(|one| one.kind == SignalKind::MONEY) {
            let missing = || not_set_up(&title_of(&SignalKind::MONEY).en);
            let look = self.money_micros.ok_or_else(missing)? * u64::from(count);
            let every = watch.every.unwrap_or(Every::Week);
            price.one_look_micros = Some(look);
            price.a_month_micros = Some(look * every.most_a_month());
            price.paid_services = vec!["Example Money".to_owned()];
        }
        Ok(Prepared {
            watch,
            things,
            price,
        })
    }

    fn start(
        &mut self,
        workspace: WorkspaceId,
        start: StartWatch,
    ) -> Answer<Result<Watch, Problem>> {
        start.check()?;
        let is_this = |kept: &&Kept| kept.workspace == workspace && kept.key == start.key;
        if let Some(kept) = self.watches.iter().find(is_this) {
            if kept.asked != start.watch {
                return Err(key_in_use(&start.key));
            }
            return Ok(Ok(kept.watch.clone()));
        }
        let prepared = self.prepare(start.watch.clone());
        let Prepared {
            watch,
            things,
            price,
        } = match prepared {
            Ok(prepared) => prepared,
            Err(problem) => return Ok(Err(problem)),
        };
        let is_same = |kept: &&Kept| {
            let there = &kept.watch;
            kept.workspace == workspace
                && there.state != WatchState::Stopped
                && there.project == watch.project
                && there.what == watch.what
                && there.kinds == watch.kinds
        };
        if let Some(kept) = self.watches.iter().find(is_same) {
            return Ok(Err(watch_exists(kept.watch.id)));
        }
        let a_month = price.a_month_micros.unwrap_or(u64::MAX);
        if a_month > LIMIT_MICROS {
            return Ok(Err(over_limit(a_month, LIMIT_MICROS)));
        }
        if a_month > start.read_a_month_micros {
            return Ok(Err(price_changed(a_month)));
        }
        let name = match things.as_slice() {
            [(key, _)] => key.clone(),
            many => format!("{} companies", many.len()),
        };
        let watch = Watch {
            id: WatchId(self.next()),
            project: watch.project,
            title: watch.title.unwrap_or(name),
            every: watch.every.unwrap_or(match watch.what {
                Watched::Companies(_) => Every::Week,
                _ => Every::Day,
            }),
            what: watch.what,
            kinds: watch.kinds,
            state: WatchState::First,
            what_for: watch.what_for,
            looked_at: None,
            next_at: Some(TEST_NOW),
        };
        let mut kept = Kept {
            workspace,
            key: start.key,
            asked: start.watch,
            watch: watch.clone(),
            things: Vec::new(),
        };
        for (key, company) in things {
            kept.things.push(Thing {
                id: ThingId(self.next()),
                key,
                company,
                known: None,
                figures: BTreeMap::new(),
            });
        }
        self.watches.push(kept);
        Ok(Ok(watch))
    }

    fn look(&mut self, watch: WatchId, at: OffsetDateTime) {
        let place = self.watches.iter().position(|kept| kept.watch.id == watch);
        let mut kept = self.watches[place.expect("a watch")].clone();
        if kept.watch.state == WatchState::Stopped {
            return;
        }
        for thing in &mut kept.things {
            if let Some(news) = self.look_at(thing, &kept.watch.what, at.date()) {
                self.keep(&kept.watch, kept.workspace, thing, news, at);
            }
        }
        kept.watch.state = WatchState::Works;
        kept.watch.looked_at = Some(at);
        kept.watch.next_at = Some(at + Duration::DAY);
        self.watches[place.expect("a watch")] = kept;
    }

    /// What is new at a thing since the look before. The first look only remembers.
    fn look_at(&self, thing: &mut Thing, what: &Watched, day: Date) -> Option<News> {
        let now = match what {
            Watched::Repository { .. } => {
                if let Some(stars) = self.stars.get(&thing.key) {
                    thing.figures.insert(day, *stars);
                }
                return None;
            }
            Watched::Page { .. } => self.pages.get(&thing.key)?,
            _ => self.ads.get(&thing.key)?,
        };
        let before = thing.known.replace(now.clone())?;
        let not_in = |lines: &[String], others: &[String]| -> Vec<String> {
            let left = lines.iter().filter(|line| !others.contains(line));
            left.cloned().collect()
        };
        let (went, came) = (not_in(&before, now), not_in(now, &before));
        if matches!(what, Watched::Page { .. }) {
            let changed = !went.is_empty() || !came.is_empty();
            return changed.then(|| news_of_page(&thing.key, went, came));
        }
        // An ad that was there once is no news when it comes back.
        let known = thing.known.as_mut()?;
        known.extend(went);
        (!came.is_empty()).then(|| news_of_ads(&thing.key, &came))
    }

    fn keep(
        &mut self,
        watch: &Watch,
        workspace: WorkspaceId,
        thing: &Thing,
        news: News,
        at: OffsetDateTime,
    ) {
        let signal = FoundSignal {
            id: SignalId(self.next()),
            watch: watch.id,
            kind: news.kind,
            company: thing.company,
            sentence: news.sentence,
            happened_on: at.date(),
            is_day_known: false,
            found_at: at,
            source_url: match &watch.what {
                Watched::Companies(_) => format!("https://jobs.example/{}", thing.key),
                _ => thing.key.clone(),
            },
            source_name: "example".to_owned(),
            count: u32::try_from(news.count).unwrap_or(u32::MAX),
            change: news.change,
            state: SignalState::New,
        };
        let event = event_of(watch, &signal);
        self.found.push((workspace, event));
        self.signals.push(Found {
            workspace,
            project: watch.project,
            signal,
        });
    }

    fn throw_out(&mut self, signal: SignalId, why: OutWhy) {
        let mut signals = self.signals.iter_mut();
        let found = signals.find(|found| found.signal.id == signal);
        let found = found.expect("a signal");
        if found.signal.state == SignalState::Out {
            return;
        }
        found.signal.state = SignalState::Out;
        let (signal, workspace) = (found.signal.clone(), found.workspace);
        let kept = self.watches.iter();
        let mut kept = kept.filter(|kept| kept.watch.id == signal.watch);
        let watch = &kept.next().expect("its watch").watch;
        let found = event_of(watch, &signal);
        self.withdrawn
            .push((workspace, ChangeWithdrawn { found, why }));
    }

    fn had(&self, workspace: WorkspaceId, ask: &AskAtCompanies, company: CompanyId) -> Had {
        let is_watched = |kept: &Kept| {
            let of_kind = kept.watch.kinds.iter().any(|one| one.kind == ask.kind);
            let at_it = |thing: &Thing| thing.company == Some(company);
            kept.workspace == workspace
                && kept.watch.project == ask.project
                && kept.watch.state != WatchState::Stopped
                && of_kind
                && kept.things.iter().any(at_it)
        };
        let first = TEST_NOW.date() - Duration::days(i64::from(ask.days) - 1);
        let signals = self.signals.iter().filter(|found| {
            let signal = &found.signal;
            found.workspace == workspace
                && found.project == ask.project
                && signal.state != SignalState::Out
                && signal.kind == ask.kind
                && signal.company == Some(company)
                && signal.happened_on >= first
        });
        match signals.map(|found| found.signal.happened_on).max() {
            Some(day) => Had::Yes(day),
            None if self.watches.iter().any(is_watched) => Had::No,
            None => Had::NotWatched,
        }
    }
}

fn event_of(watch: &Watch, signal: &FoundSignal) -> ChangeFound {
    ChangeFound {
        signal_id: signal.id,
        project_id: watch.project,
        watch_id: watch.id,
        what_for: watch.what_for.clone(),
        kind: signal.kind.clone(),
        company_id: signal.company,
        happened_on: signal.happened_on,
    }
}

#[async_trait]
impl Watches for FakeWatches {
    async fn kinds(&self, call: &Call, _: ProjectId) -> Answer<Vec<KindHere>> {
        call.scope()?;
        let has_money = self.state().money_micros.is_some();
        let kinds = [
            (SignalKind::JOB_ADS, true),
            (SignalKind::MONEY, false),
            (SignalKind::NUMBERS, true),
            (SignalKind::PAGE, true),
        ];
        let here = kinds.map(|(kind, is_free)| KindHere {
            title: title_of(&kind),
            needs: if is_free || has_money {
                Needs::Nothing
            } else {
                Needs::Service
            },
            kind,
            is_free,
        });
        Ok(here.to_vec())
    }

    async fn price(&self, call: &Call, watch: NewWatch) -> Answer<Result<WatchPrice, Problem>> {
        call.scope()?;
        let prepared = self.state().prepare(watch);
        Ok(prepared.map(|prepared| prepared.price))
    }

    async fn watch(&self, call: &Call, start: StartWatch) -> Answer<Result<Watch, Problem>> {
        let workspace = call.scope()?.workspace();
        self.state().start(workspace, start)
    }

    async fn stop(&self, call: &Call, stop: StopWatch) -> Answer<Result<Watch, Problem>> {
        let workspace = call.scope()?.workspace();
        let mut state = self.state();
        let Some(kept) = state.find(workspace, stop.project, stop.watch) else {
            return Ok(Err(watch_not_found()));
        };
        kept.watch.state = WatchState::Stopped;
        kept.watch.next_at = None;
        Ok(Ok(kept.watch.clone()))
    }

    async fn found(&self, call: &Call, ask: AskFound) -> Answer<Vec<FoundSignal>> {
        let workspace = call.scope()?.workspace();
        ask.check()?;
        let state = self.state();
        let fits = |found: &&Found| {
            let signal = &found.signal;
            found.workspace == workspace
                && found.project == ask.project
                && signal.state != SignalState::Out
                && ask.since.is_none_or(|since| signal.found_at >= since)
                && (ask.kinds.is_empty() || ask.kinds.contains(&signal.kind))
                && ask.company.is_none_or(|one| signal.company == Some(one))
                && ask.watch.is_none_or(|one| signal.watch == one)
                && (ask.ids.is_empty() || ask.ids.contains(&signal.id))
        };
        let own = state.signals.iter().filter(fits);
        let mut signals: Vec<FoundSignal> = own.map(|found| found.signal.clone()).collect();
        signals.sort_by_key(|signal| std::cmp::Reverse((signal.found_at, signal.id)));
        signals.truncate(usize::try_from(ask.limit).unwrap_or(usize::MAX));
        Ok(signals)
    }

    async fn at_companies(&self, call: &Call, ask: AskAtCompanies) -> Answer<Vec<AtCompany>> {
        let workspace = call.scope()?.workspace();
        ask.check()?;
        let state = self.state();
        let companies = ask.companies.iter();
        let answers = companies.map(|company| AtCompany {
            company: *company,
            had: state.had(workspace, &ask, *company),
        });
        Ok(answers.collect())
    }

    async fn figures(
        &self,
        call: &Call,
        ask: AskFigures,
    ) -> Answer<Result<Vec<ThingFigures>, Problem>> {
        let workspace = call.scope()?.workspace();
        ask.check()?;
        let mut state = self.state();
        let Some(kept) = state.find(workspace, ask.project, ask.watch) else {
            return Ok(Err(watch_not_found()));
        };
        let days = (ask.last - ask.first).whole_days() + 1;
        let is_asked = |thing: &&Thing| ask.thing.is_none_or(|one| one == thing.id);
        let figures_of = |thing: &Thing| {
            let day_of = |number| {
                let day = ask.first + Duration::days(number);
                let value = thing.figures.get(&day).copied();
                let value = value.filter(|_| ask.measure == STARS);
                DayFigure { day, value }
            };
            ThingFigures {
                thing: thing.id,
                name: thing.key.clone(),
                days: (0..days).map(day_of).collect(),
            }
        };
        let things = kept.things.iter().filter(is_asked);
        Ok(Ok(things.map(figures_of).collect()))
    }
}
