// SPDX-License-Identifier: Apache-2.0
//! What every implementation of this contract holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn the_first_look_is_no_news() {
//!     conformance::looking(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, without any watch.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::Call;
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_people_api::CompanyId;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, call_in, two_workspaces};
use time::{Duration, OffsetDateTime};

use crate::{
    AskAtCompanies, AskFigures, AskFound, Change, ChangeFound, ChangeWithdrawn, FoundSignal, Had,
    MAX_COMPANIES, MAX_FOUND, Needs, NewWatch, OutWhy, SignalId, SignalKind, StartWatch, StopWatch,
    Watch, WatchId, WatchPrice, WatchState, Watched, WatchedKind, Watches, WhichCompanies,
};

/// What a suite needs of the thing it tests: its service, and a made-up web around it.
///
/// The addresses are of `.example`. The module gives its readers and tools the pages, ads and stars that are written down
/// here, so no test asks a real service.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The service under test.
    fn watches(&self) -> Arc<dyn Watches>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Makes a company with this site.
    async fn add_company(&self, workspace: &Workspace, project: ProjectId, site: &str)
    -> CompanyId;

    /// Nothing is at this address or site.
    fn leave_empty(&self, address: &str);

    /// These lines stand on this page from now on.
    fn write_page(&self, address: &str, lines: &[&str]);

    /// The company with this site has these job ads from now on, on a free board.
    fn post_ads(&self, site: &str, titles: &[&str]);

    /// The repository has so many stars from now on. Nothing: nobody can read it.
    fn count_stars(&self, repository: &str, stars: Option<f64>);

    /// Connects a service that knows who raised money, for this price a company, in millionths of a US dollar.
    async fn connect_money(&self, workspace: &Workspace, micros: u64);

    /// Lets the watch look at this time, and waits until it is done.
    async fn look(&self, workspace: &Workspace, watch: WatchId, at: OffsetDateTime);

    /// Throws a signal out, as a person does it on its page.
    async fn throw_out(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        signal: SignalId,
        why: OutWhy,
    );

    /// The events [`ChangeFound`] of this workspace, the oldest first.
    async fn events_found(&self, workspace: &Workspace) -> Vec<ChangeFound>;

    /// The events [`ChangeWithdrawn`] of this workspace, the oldest first.
    async fn events_withdrawn(&self, workspace: &Workspace) -> Vec<ChangeWithdrawn>;
}

const PRICES: &str = "https://forno.example/prices";
const OVEN: &str = "https://github.com/bakery/oven-control";
const LUA: &str = "padaria-lua.example";

/// A project of Acme, and what the steps below ask.
struct Desk<'a, B> {
    bench: &'a B,
    watches: Arc<dyn Watches>,
    acme: Workspace,
    birch: Workspace,
    project: ProjectId,
    call: Call,
}

fn page(address: &str) -> Watched {
    Watched::Page {
        address: address.to_owned(),
        part: None,
    }
}

fn sites(sites: &[&str]) -> Watched {
    let sites = sites.iter().map(|site| (*site).to_owned()).collect();
    Watched::Companies(WhichCompanies::Sites(sites))
}

fn competitor(number: u64) -> RecordRef {
    let module = ModuleId::from_static("domains");
    let kind = RecordKind::from_static("competitor");
    RecordRef::new(module, kind, CountedIds::nth(0xC0_0000 + number))
}

fn code_of<T: std::fmt::Debug>(answer: Result<T, Problem>) -> String {
    answer.expect_err("a refusal").code.into_owned()
}

fn days_ago(days: i64) -> OffsetDateTime {
    TEST_NOW - Duration::days(days)
}

impl<'a, B: Bench> Desk<'a, B> {
    async fn new(bench: &'a B) -> Self {
        let [acme, birch] = two_workspaces();
        Self {
            bench,
            watches: bench.watches(),
            project: bench.add_project(&acme).await,
            call: call_in(&acme),
            acme,
            birch,
        }
    }

    fn asked(&self, what: Watched, kinds: &[SignalKind]) -> NewWatch {
        NewWatch {
            project: self.project,
            title: None,
            what,
            kinds: kinds.iter().cloned().map(WatchedKind::plain).collect(),
            every: None,
            what_for: None,
        }
    }

    async fn price(&self, watch: NewWatch) -> Result<WatchPrice, Problem> {
        let price = self.watches.price(&self.call, watch).await;
        price.expect("an answer")
    }

    async fn try_start(
        &self,
        key: &str,
        watch: NewWatch,
        read_a_month_micros: u64,
    ) -> Result<Watch, Problem> {
        let start = StartWatch {
            key: key.to_owned(),
            watch,
            read_a_month_micros,
            actor: Actor::LocalOwner,
        };
        let started = self.watches.watch(&self.call, start).await;
        started.expect("an answer")
    }

    /// Starts a free watch.
    async fn start(&self, what: Watched, kind: SignalKind) -> WatchId {
        let key = format!("suite:{what:?}");
        let key = key.chars().take(crate::KEY_LENGTH).collect::<String>();
        let watch = self.asked(what, &[kind]);
        let started = self.try_start(&key, watch, 0).await;
        started.expect("a watch").id
    }

    async fn look(&self, watch: WatchId, at: OffsetDateTime) {
        self.bench.look(&self.acme, watch, at).await;
    }

    fn all(&self) -> AskFound {
        AskFound {
            project: self.project,
            since: None,
            kinds: Vec::new(),
            company: None,
            watch: None,
            ids: Vec::new(),
            limit: MAX_FOUND,
        }
    }

    async fn found(&self, ask: AskFound) -> Vec<FoundSignal> {
        let found = self.watches.found(&self.call, ask).await;
        found.expect("an answer")
    }

    async fn had(&self, companies: &[CompanyId], days: u16) -> Vec<Had> {
        let ask = AskAtCompanies {
            project: self.project,
            companies: companies.to_vec(),
            kind: SignalKind::JOB_ADS,
            days,
        };
        let answers = self.watches.at_companies(&self.call, ask).await;
        let answers = answers.expect("an answer");
        let order: Vec<CompanyId> = answers.iter().map(|one| one.company).collect();
        assert_eq!(order, companies, "in the order of the question");
        answers.into_iter().map(|one| one.had).collect()
    }
}

/// One key is one watch, the same thing is watched once, and a refusal keeps nothing.
pub async fn starting(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    bench.write_page(PRICES, &["Rondo 60: 49 €"]);
    let asked = NewWatch {
        title: Some(" Prices of Forno ".to_owned()),
        what_for: Some(competitor(1)),
        ..desk.asked(page(PRICES), &[SignalKind::PAGE])
    };
    let price = desk.price(asked.clone()).await.expect("a price");
    assert!(price.is_free() && price.things == 1, "{price:?}");
    let first = desk.try_start("a", asked.clone(), 0).await;
    let first = first.expect("a watch");
    assert_eq!(first.title, "Prices of Forno");
    assert_eq!(first.state, WatchState::First);
    assert_eq!(first.what_for, Some(competitor(1)));
    assert_eq!(first.looked_at, None);
    assert!(first.next_at.is_some(), "the first look follows");

    let again = desk.try_start("a", asked.clone(), 0).await;
    assert_eq!(again.expect("the watch").id, first.id, "one key, one watch");
    let another = desk.try_start("b", asked.clone(), 0).await;
    let another = another.expect_err("it is watched");
    assert_eq!(&*another.code, "watch_exists");
    let start = StartWatch {
        key: "a".to_owned(),
        watch: desk.asked(page(OVEN), &[SignalKind::PAGE]),
        read_a_month_micros: 0,
        actor: Actor::LocalOwner,
    };
    let mistake = desk.watches.watch(&desk.call, start).await;
    assert_eq!(mistake.expect_err("a mistake").code, "key_in_use");

    let nowhere = "https://nowhere.example/prices";
    bench.leave_empty(nowhere);
    let asked = desk.asked(page(nowhere), &[SignalKind::PAGE]);
    assert_eq!(code_of(desk.price(asked.clone()).await), "not_found");
    assert_eq!(code_of(desk.try_start("c", asked, 0).await), "not_found");
    let ads_of_a_page = desk.asked(page(OVEN), &[SignalKind::JOB_ADS]);
    let refused = desk.try_start("c", ads_of_a_page, 0).await;
    assert_eq!(code_of(refused), "validation_failed");
    let free = desk.asked(sites(&[LUA]), &[SignalKind::JOB_ADS]);
    let started = desk.try_start("c", free, 0).await;
    started.expect("a refused start leaves its key free");
}

/// What is paid is read before, stays under the limit, and needs somebody who can do it.
pub async fn paying(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let asked = desk.asked(sites(&[LUA, "forno.example"]), &[SignalKind::MONEY]);
    assert_eq!(code_of(desk.price(asked.clone()).await), "not_set_up");
    let refused = desk.try_start("a", asked.clone(), u64::MAX).await;
    assert_eq!(code_of(refused), "not_set_up");
    let needs = async || {
        let kinds = desk.watches.kinds(&desk.call, desk.project).await;
        let kinds = kinds.expect("an answer");
        let money = kinds.iter().find(|one| one.kind == SignalKind::MONEY);
        let ads = kinds.iter().find(|one| one.kind == SignalKind::JOB_ADS);
        assert!(ads.expect("job ads").is_free);
        let money = money.expect("money");
        assert!(!money.is_free);
        money.needs
    };
    assert_eq!(needs().await, Needs::Service);

    bench.connect_money(&desk.acme, 4_000).await;
    assert_eq!(needs().await, Needs::Nothing);
    let price = desk.price(asked.clone()).await.expect("a price");
    assert_eq!((price.things, price.one_look_micros), (2, Some(8_000)));
    assert_eq!(price.a_month_micros, Some(40_000), "five Mondays at most");
    assert_eq!(price.paid_services.len(), 1);
    let refused = desk.try_start("a", asked.clone(), 39_999).await;
    assert_eq!(code_of(refused), "price_changed");
    let started = desk.try_start("a", asked, 40_000).await;
    started.expect("a watch");

    bench.connect_money(&desk.acme, 2_000_000).await;
    let dear = desk.asked(sites(&["third.example"]), &[SignalKind::MONEY]);
    let refused = desk.try_start("b", dear, u64::MAX).await;
    assert_eq!(code_of(refused), "over_limit");
}

/// The first look is no news. After that each change is told once, with its source and its day, and by an event.
pub async fn looking(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let before = ["Prices", "Rondo 60: 49 €"];
    bench.write_page(PRICES, &before);
    let asked = NewWatch {
        what_for: Some(competitor(1)),
        ..desk.asked(page(PRICES), &[SignalKind::PAGE])
    };
    let watch = desk.try_start("a", asked, 0).await.expect("a watch").id;
    desk.look(watch, days_ago(3)).await;
    assert_eq!(
        desk.found(desk.all()).await,
        [],
        "what was there is no news"
    );
    desk.look(watch, days_ago(2)).await;
    assert_eq!(desk.found(desk.all()).await, [], "nothing changed");

    bench.write_page(PRICES, &["Prices", "Rondo 60: 59 €"]);
    desk.look(watch, days_ago(1)).await;
    desk.look(watch, TEST_NOW).await;
    let found = desk.found(desk.all()).await;
    let [signal] = found.as_slice() else {
        panic!("one change is one signal, not {found:?}");
    };
    assert_eq!((signal.watch, &signal.kind), (watch, &SignalKind::PAGE));
    assert_eq!(signal.happened_on, days_ago(1).date());
    assert_eq!(signal.source_url, PRICES);
    let texts = [
        &signal.sentence.en,
        &signal.sentence.de,
        &signal.source_name,
    ];
    assert!(texts.iter().all(|text| !text.is_empty()), "{signal:?}");
    let change = Change {
        went: vec!["Rondo 60: 49 €".to_owned()],
        came: vec!["Rondo 60: 59 €".to_owned()],
    };
    assert_eq!(signal.change, Some(change));

    let events = bench.events_found(&desk.acme).await;
    let [event] = events.as_slice() else {
        panic!("one event for one signal, not {events:?}");
    };
    assert_eq!((event.signal_id, event.watch_id), (signal.id, watch));
    assert_eq!(event.project_id, desk.project);
    assert_eq!(event.what_for, Some(competitor(1)));
    assert_eq!(event.happened_on, signal.happened_on);
}

/// What was found is read by project, watch, company, kind and time, and a company nobody watches is no "no".
pub async fn finding(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let lua = bench.add_company(&desk.acme, desk.project, LUA).await;
    let forno = bench
        .add_company(&desk.acme, desk.project, "forno.example")
        .await;
    let nobody = bench
        .add_company(&desk.acme, desk.project, "unwatched.example")
        .await;
    bench.post_ads(LUA, &["Baker"]);
    bench.post_ads("forno.example", &["Cook"]);
    bench.write_page(PRICES, &["49 €"]);
    let both = Watched::Companies(WhichCompanies::These(vec![lua, forno]));
    let ads = desk.start(both, SignalKind::JOB_ADS).await;
    let prices = desk.start(page(PRICES), SignalKind::PAGE).await;
    desk.look(ads, days_ago(9)).await;
    desk.look(prices, days_ago(9)).await;
    assert_eq!(
        desk.had(&[nobody, lua], 30).await,
        [Had::NotWatched, Had::No]
    );

    bench.post_ads(LUA, &["Head baker", "Baker", "Driver"]);
    bench.write_page(PRICES, &["59 €"]);
    desk.look(ads, days_ago(5)).await;
    desk.look(prices, days_ago(2)).await;
    let found = desk.found(desk.all()).await;
    let watches: Vec<WatchId> = found.iter().map(|signal| signal.watch).collect();
    assert_eq!(watches, [prices, ads], "the newest first");
    let of_lua = &found[1];
    assert_eq!((of_lua.company, of_lua.count), (Some(lua), 2));

    let ids = |signals: Vec<FoundSignal>| -> Vec<SignalId> {
        signals.into_iter().map(|signal| signal.id).collect()
    };
    let only_lua = [
        AskFound {
            watch: Some(ads),
            ..desk.all()
        },
        AskFound {
            company: Some(lua),
            ..desk.all()
        },
        AskFound {
            kinds: vec![SignalKind::JOB_ADS],
            ..desk.all()
        },
        AskFound {
            ids: vec![of_lua.id],
            ..desk.all()
        },
    ];
    for ask in only_lua {
        assert_eq!(ids(desk.found(ask.clone()).await), [of_lua.id], "{ask:?}");
    }
    let newest = [
        AskFound {
            since: Some(days_ago(2)),
            ..desk.all()
        },
        AskFound {
            limit: 1,
            ..desk.all()
        },
    ];
    for ask in newest {
        assert_eq!(ids(desk.found(ask.clone()).await), [found[0].id], "{ask:?}");
    }

    let day = Had::Yes(days_ago(5).date());
    assert_eq!(desk.had(&[forno, lua], 6).await, [Had::No, day]);
    assert_eq!(desk.had(&[lua], 5).await, [Had::No], "today is one of them");

    let elsewhere = AskFound {
        project: bench.add_project(&desk.acme).await,
        ..desk.all()
    };
    assert_eq!(desk.found(elsewhere).await, [], "another project");
    let birch = desk.watches.found(&call_in(&desk.birch), desk.all()).await;
    assert_eq!(birch.expect("an answer"), [], "another workspace");
    let many = AskFound {
        limit: MAX_FOUND + 1,
        ..desk.all()
    };
    let refused = desk.watches.found(&desk.call, many).await;
    assert_eq!(refused.expect_err("too many").code, "out_of_range");
    let many = AskAtCompanies {
        project: desk.project,
        companies: vec![lua; MAX_COMPANIES + 1],
        kind: SignalKind::JOB_ADS,
        days: 30,
    };
    let refused = desk.watches.at_companies(&desk.call, many).await;
    assert_eq!(refused.expect_err("too many").code, "out_of_range");
}

/// What somebody threw out is gone, others hear of it once, and it does not come back.
pub async fn throwing_out(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let lua = bench.add_company(&desk.acme, desk.project, LUA).await;
    bench.post_ads(LUA, &["Baker"]);
    let which = Watched::Companies(WhichCompanies::These(vec![lua]));
    let watch = desk.start(which, SignalKind::JOB_ADS).await;
    desk.look(watch, days_ago(9)).await;
    bench.post_ads(LUA, &["Baker", "Driver"]);
    desk.look(watch, days_ago(8)).await;
    let found = desk.found(desk.all()).await;
    let signal = found.first().expect("a signal").id;

    let out = OutWhy::NotTrue;
    bench.throw_out(&desk.acme, desk.project, signal, out).await;
    assert_eq!(desk.found(desk.all()).await, []);
    assert_eq!(desk.had(&[lua], 30).await, [Had::No], "it counts no more");
    let events = bench.events_withdrawn(&desk.acme).await;
    let [event] = events.as_slice() else {
        panic!("one event for one press, not {events:?}");
    };
    assert_eq!((event.found.signal_id, event.why), (signal, out));

    bench.post_ads(LUA, &["Baker"]);
    desk.look(watch, days_ago(7)).await;
    bench.post_ads(LUA, &["Driver", "Baker"]);
    desk.look(watch, days_ago(6)).await;
    assert_eq!(desk.found(desk.all()).await, [], "it stays out");
}

/// A watch ends for good, and what it found stays.
pub async fn stopping(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    bench.write_page(PRICES, &["49 €"]);
    let watch = desk.start(page(PRICES), SignalKind::PAGE).await;
    desk.look(watch, days_ago(3)).await;
    bench.write_page(PRICES, &["59 €"]);
    desk.look(watch, days_ago(2)).await;
    let stop = |project, watch| StopWatch {
        project,
        watch,
        actor: Actor::LocalOwner,
    };
    let own = stop(desk.project, watch);
    for _ in 0..2 {
        let stopped = desk.watches.stop(&desk.call, own.clone()).await;
        let stopped = stopped.expect("an answer").expect("the watch");
        assert_eq!(
            (stopped.state, stopped.next_at),
            (WatchState::Stopped, None)
        );
    }
    bench.write_page(PRICES, &["69 €"]);
    desk.look(watch, days_ago(1)).await;
    assert_eq!(desk.found(desk.all()).await.len(), 1, "what it found stays");

    let elsewhere = bench.add_project(&desk.acme).await;
    let refused = desk.watches.stop(&desk.call, stop(elsewhere, watch)).await;
    assert_eq!(code_of(refused.expect("an answer")), "not_found");
    let birch = desk.watches.stop(&call_in(&desk.birch), own).await;
    assert_eq!(code_of(birch.expect("an answer")), "not_found");
    let again = desk.asked(page(PRICES), &[SignalKind::PAGE]);
    let again = desk.try_start("again", again, 0).await;
    assert_ne!(again.expect("a new watch").id, watch);
}

/// A number has one figure a day, and a day nobody could read is a gap.
pub async fn counting(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let what = Watched::Repository {
        address: OVEN.to_owned(),
    };
    let watch = desk.start(what, SignalKind::NUMBERS).await;
    for (day, stars) in [(3, Some(40.0)), (2, None), (1, Some(0.0)), (1, Some(44.0))] {
        bench.count_stars(OVEN, stars);
        desk.look(watch, days_ago(day)).await;
    }
    let ask = |project, measure: &str| AskFigures {
        project,
        watch,
        thing: None,
        measure: measure.to_owned(),
        first: days_ago(4).date(),
        last: TEST_NOW.date(),
    };
    let own = ask(desk.project, "stars");
    let read = desk.watches.figures(&desk.call, own.clone()).await;
    let read = read.expect("an answer").expect("figures");
    let [figures] = read.as_slice() else {
        panic!("one repository, not {read:?}");
    };
    let values: Vec<Option<f64>> = figures.days.iter().map(|day| day.value).collect();
    let expected = [None, Some(40.0), None, Some(44.0), None];
    assert_eq!(values, expected, "a gap is no 0, and a day has one figure");
    let first = figures.days.first().expect("a day").day;
    assert_eq!(first, days_ago(4).date());

    let one = AskFigures {
        thing: Some(figures.thing),
        ..own.clone()
    };
    let one = desk.watches.figures(&desk.call, one).await;
    assert_eq!(one.expect("an answer").expect("figures"), read);
    let elsewhere = ask(bench.add_project(&desk.acme).await, "stars");
    let refused = desk.watches.figures(&desk.call, elsewhere).await;
    assert_eq!(code_of(refused.expect("an answer")), "not_found");
    let backwards = AskFigures {
        first: TEST_NOW.date(),
        last: days_ago(1).date(),
        ..own
    };
    let refused = desk.watches.figures(&desk.call, backwards).await;
    assert_eq!(refused.expect_err("a mistake").code, "wrong_days");
}
