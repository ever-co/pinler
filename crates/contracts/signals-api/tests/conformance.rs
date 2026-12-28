// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite, and the suite notices each fault planted into it.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_people_api::CompanyId;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_signals_api::testing::FakeWatches;
use ever_pinler_signals_api::testing::conformance::{self, Bench};
use ever_pinler_signals_api::{
    AskAtCompanies, AskFigures, AskFound, AtCompany, ChangeFound, ChangeWithdrawn, FoundSignal,
    Had, KindHere, MAX_COMPANIES, MAX_FOUND, NewWatch, OutWhy, SignalId, StartWatch, StopWatch,
    ThingFigures, Watch, WatchId, WatchPrice, WatchState, Watches,
};
use ever_pinler_test_utils::CountedIds;
use time::OffsetDateTime;

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    StartsTwice,
    WatchesNothing,
    KeepsTheKeyOfARefusal,
    ForgetsWhatItIsFor,
    StartsAtAnyPrice,
    SaysItIsFree,
    ShowsEveryProject,
    ShowsTheOldestFirst,
    ReadsAnyNumber,
    ForgetsTheTime,
    ForgetsTheCompany,
    SaysNoForNotWatched,
    MixesTheOrder,
    LosesTheChange,
    TellsNobody,
    TellsTwice,
    ShowsWhatIsOut,
    WithdrawsInSilence,
    StopsForEverybody,
    LooksAfterTheStop,
    WritesZeroForAGap,
    TakesAnyDays,
}

#[derive(Default)]
struct Around {
    counted: u64,
    projects: Vec<ProjectId>,
    /// Every signal by the moment it was thrown out.
    out: Vec<FoundSignal>,
    refused: Vec<String>,
}

struct Careless {
    inner: FakeWatches,
    fault: Fault,
    around: Arc<Mutex<Around>>,
}

impl Careless {
    fn count(&self) -> u64 {
        let mut around = self.around.lock().expect("what stands around");
        around.counted += 1;
        around.counted
    }

    fn projects(&self) -> Vec<ProjectId> {
        self.around.lock().expect("the projects").projects.clone()
    }
}

#[async_trait]
impl Watches for Careless {
    async fn kinds(&self, call: &Call, project: ProjectId) -> Answer<Vec<KindHere>> {
        self.inner.kinds(call, project).await
    }

    async fn price(&self, call: &Call, watch: NewWatch) -> Answer<Result<WatchPrice, Problem>> {
        let price = self.inner.price(call, watch).await?;
        Ok(price.map(|price| match self.fault {
            Fault::SaysItIsFree => WatchPrice::free(price.things),
            _ => price,
        }))
    }

    async fn watch(&self, call: &Call, mut start: StartWatch) -> Answer<Result<Watch, Problem>> {
        let key = start.key.clone();
        match self.fault {
            Fault::StartsTwice => {
                let number = self.count();
                start.key = format!("{key}:{number}");
                start.watch.title = Some(format!("Watch {number}"));
            }
            Fault::WatchesNothing => {
                if let Ok(Err(refused)) = self.inner.price(call, start.watch.clone()).await
                    && refused.code == "not_found"
                {
                    let ask = NewWatch {
                        what: ever_pinler_signals_api::testing::start_of("https://a.example", 1)
                            .watch
                            .what,
                        ..start.watch.clone()
                    };
                    start.watch = ask;
                }
            }
            Fault::ForgetsWhatItIsFor => start.watch.what_for = None,
            Fault::StartsAtAnyPrice => start.read_a_month_micros = u64::MAX,
            Fault::KeepsTheKeyOfARefusal => {
                let around = self.around.lock().expect("what was refused");
                if around.refused.contains(&key) {
                    return Err(ever_pinler_signals_api::key_in_use(&key));
                }
            }
            _ => {}
        }
        let started = self.inner.watch(call, start).await?;
        if started.is_err() {
            let mut around = self.around.lock().expect("what was refused");
            around.refused.push(key);
        }
        Ok(started)
    }

    async fn stop(&self, call: &Call, stop: StopWatch) -> Answer<Result<Watch, Problem>> {
        let stopped = self.inner.stop(call, stop.clone()).await?;
        if self.fault != Fault::StopsForEverybody || stopped.is_ok() {
            return Ok(stopped);
        }
        for project in self.projects() {
            let stop = StopWatch {
                project,
                ..stop.clone()
            };
            let stopped = self.inner.stop(call, stop).await?;
            if stopped.is_ok() {
                return Ok(stopped);
            }
        }
        Ok(stopped)
    }

    async fn found(&self, call: &Call, mut ask: AskFound) -> Answer<Vec<FoundSignal>> {
        match self.fault {
            Fault::ReadsAnyNumber => ask.limit = ask.limit.min(MAX_FOUND),
            Fault::ForgetsTheTime => ask.since = None,
            Fault::ForgetsTheCompany => ask.company = None,
            _ => {}
        }
        let mut found = self.inner.found(call, ask.clone()).await?;
        match self.fault {
            Fault::ShowsEveryProject => {
                for project in self.projects() {
                    let ask = AskFound {
                        project,
                        ..ask.clone()
                    };
                    found.extend(self.inner.found(call, ask).await?);
                }
                let mut seen = std::collections::BTreeSet::new();
                found.retain(|signal| seen.insert(signal.id));
            }
            Fault::ShowsTheOldestFirst => found.reverse(),
            Fault::LosesTheChange => found.iter_mut().for_each(|signal| signal.change = None),
            Fault::ShowsWhatIsOut => {
                let around = self.around.lock().expect("what is out");
                found.extend(around.out.clone());
            }
            _ => {}
        }
        Ok(found)
    }

    async fn at_companies(&self, call: &Call, mut ask: AskAtCompanies) -> Answer<Vec<AtCompany>> {
        if self.fault == Fault::ReadsAnyNumber {
            ask.companies.truncate(MAX_COMPANIES);
        }
        let mut answers = self.inner.at_companies(call, ask).await?;
        match self.fault {
            Fault::SaysNoForNotWatched => {
                for answer in &mut answers {
                    if answer.had == Had::NotWatched {
                        answer.had = Had::No;
                    }
                }
            }
            Fault::MixesTheOrder => answers.sort_by_key(|answer| answer.company),
            _ => {}
        }
        Ok(answers)
    }

    async fn figures(
        &self,
        call: &Call,
        mut ask: AskFigures,
    ) -> Answer<Result<Vec<ThingFigures>, Problem>> {
        if self.fault == Fault::TakesAnyDays && ask.last < ask.first {
            std::mem::swap(&mut ask.first, &mut ask.last);
        }
        let mut read = self.inner.figures(call, ask).await?;
        if self.fault == Fault::WritesZeroForAGap
            && let Ok(figures) = &mut read
        {
            let days = figures.iter_mut().flat_map(|thing| &mut thing.days);
            days.for_each(|day| day.value = Some(day.value.unwrap_or(0.0)));
        }
        Ok(read)
    }
}

struct FakeBench {
    inner: FakeWatches,
    fault: Fault,
    around: Arc<Mutex<Around>>,
}

impl FakeBench {
    fn with(fault: Fault) -> Self {
        Self {
            inner: FakeWatches::new(),
            fault,
            around: Arc::default(),
        }
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn watches(&self) -> Arc<dyn Watches> {
        if self.fault == Fault::None {
            return Arc::new(self.inner.clone());
        }
        Arc::new(Careless {
            inner: self.inner.clone(),
            fault: self.fault,
            around: Arc::clone(&self.around),
        })
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        let mut around = self.around.lock().expect("what stands around");
        around.counted += 1;
        let project = ProjectId(CountedIds::nth(0xA0_0000 + around.counted));
        around.projects.push(project);
        project
    }

    async fn add_company(&self, _: &Workspace, project: ProjectId, site: &str) -> CompanyId {
        self.inner.know_company(project, site)
    }

    fn leave_empty(&self, address: &str) {
        self.inner.leave_empty(address);
    }

    fn write_page(&self, address: &str, lines: &[&str]) {
        self.inner.write_page(address, lines);
    }

    fn post_ads(&self, site: &str, titles: &[&str]) {
        self.inner.post_ads(site, titles);
    }

    fn count_stars(&self, repository: &str, stars: Option<f64>) {
        self.inner.count_stars(repository, stars);
    }

    async fn connect_money(&self, _: &Workspace, micros: u64) {
        self.inner.connect_money(micros);
    }

    async fn look(&self, workspace: &Workspace, watch: WatchId, at: OffsetDateTime) {
        self.inner.look(watch, at);
        if self.fault == Fault::LooksAfterTheStop {
            self.inner.look_even_when_stopped(workspace.id, watch, at);
        }
    }

    async fn throw_out(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        signal: SignalId,
        why: OutWhy,
    ) {
        let call = ever_pinler_test_utils::call_in(workspace);
        let ask = AskFound {
            project,
            since: None,
            kinds: Vec::new(),
            company: None,
            watch: None,
            ids: vec![signal],
            limit: 1,
        };
        let found = self.inner.found(&call, ask).await.expect("the signal");
        let mut around = self.around.lock().expect("what is out");
        around.out.extend(found);
        drop(around);
        self.inner.throw_out(signal, why);
    }

    async fn events_found(&self, workspace: &Workspace) -> Vec<ChangeFound> {
        let mut events = self.inner.events_found(workspace.id);
        match self.fault {
            Fault::TellsNobody => events.clear(),
            Fault::TellsTwice => events.extend(events.clone()),
            _ => {}
        }
        events
    }

    async fn events_withdrawn(&self, workspace: &Workspace) -> Vec<ChangeWithdrawn> {
        if self.fault == Fault::WithdrawsInSilence {
            return Vec::new();
        }
        self.inner.events_withdrawn(workspace.id)
    }
}

/// Runs every case with this fault, and answers the names of those that failed.
async fn failed(fault: Fault) -> Vec<&'static str> {
    macro_rules! run {
        ($($case:ident),+ $(,)?) => {{
            let mut failed = Vec::new();
            $(
                let bench = FakeBench::with(fault);
                let case = tokio::spawn(async move { conformance::$case(&bench).await });
                if case.await.is_err() {
                    failed.push(stringify!($case));
                }
            )+
            failed
        }};
    }
    run!(
        starting,
        paying,
        looking,
        finding,
        throwing_out,
        stopping,
        counting,
    )
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(failed(Fault::None).await, [] as [&str; 0]);
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let table = [
        (Fault::StartsTwice, "starting"),
        (Fault::WatchesNothing, "starting"),
        (Fault::KeepsTheKeyOfARefusal, "starting"),
        (Fault::ForgetsWhatItIsFor, "starting"),
        (Fault::StartsAtAnyPrice, "paying"),
        (Fault::SaysItIsFree, "paying"),
        (Fault::LosesTheChange, "looking"),
        (Fault::TellsNobody, "looking"),
        (Fault::TellsTwice, "looking"),
        (Fault::ShowsEveryProject, "finding"),
        (Fault::ShowsTheOldestFirst, "finding"),
        (Fault::ReadsAnyNumber, "finding"),
        (Fault::ForgetsTheTime, "finding"),
        (Fault::ForgetsTheCompany, "finding"),
        (Fault::SaysNoForNotWatched, "finding"),
        (Fault::MixesTheOrder, "finding"),
        (Fault::ShowsWhatIsOut, "throwing_out"),
        (Fault::WithdrawsInSilence, "throwing_out"),
        (Fault::StopsForEverybody, "stopping"),
        (Fault::LooksAfterTheStop, "stopping"),
        (Fault::WritesZeroForAGap, "counting"),
        (Fault::TakesAnyDays, "counting"),
    ];
    for (fault, case) in table {
        let failed = failed(fault).await;
        assert!(
            failed.contains(&case),
            "{fault:?} fails {failed:?}, not {case}"
        );
    }
}

#[tokio::test]
async fn a_watch_of_another_module_says_what_it_is_for() {
    let start = ever_pinler_signals_api::testing::start_of("https://forno.example/prices", 1);
    let [acme, _] = ever_pinler_test_utils::two_workspaces();
    let fake = FakeWatches::new();
    let call = ever_pinler_test_utils::call_in(&acme);
    let started = fake.watch(&call, start).await.expect("an answer");
    let watch = started.expect("a watch");
    assert_eq!(watch.state, WatchState::First);
    fake.write_page("https://forno.example/prices", &["49 €"]);
    fake.look(watch.id, ever_pinler_test_utils::TEST_NOW);
    assert_eq!(fake.events_found(acme.id), []);
}
