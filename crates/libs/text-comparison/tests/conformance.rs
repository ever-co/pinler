// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite, and the suite notices each fault planted into it.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::{Arc, Mutex};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_templates_api::{
    Compared, ComparisonId, ComparisonStands, ComparisonState, Getter, Letter, Measure, PickTexts,
    ReadComparisons, StartComparison, StopComparison, TellCounts, TemplateComparisons, VersionId,
};
use ever_pinler_test_utils::{
    CountedIds, FakeTransaction, FakeTransactions, TEST_NOW, Transactions, two_workspaces,
};
use ever_pinler_text_comparison::testing::FakeComparisons;
use ever_pinler_text_comparison::testing::conformance::{self, Bench, SentMail};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

/// The project a bench makes first.
const FIRST: ProjectId = ProjectId(CountedIds::nth(1));

/// One method of the service that names a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    Stop,
    Pick,
    Read,
    Tell,
}

const METHODS: [Method; 4] = [Method::Stop, Method::Pick, Method::Read, Method::Tell];

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    FromAnotherProject(Method),
    FromAnotherWorkspace(Method),
    MakesAnotherOne,
    SharesItsKeys,
    TakesTheSecondStart,
    TakesTextsOfOthers,
    TakesOneText,
    KeepsWhatStarted,
    KeepsTheStop,
    KeepsWhatWasTold,
    PicksAnew,
    PicksOneText,
    PicksMoreOfTheFirst,
    PicksTheSameInEach,
    PicksTheFirstAfterTheEnd,
    PicksInAnyOrder,
    PicksForAnyNumber,
    ReadsInAnyOrder,
    ReadsAnyNumber,
    CountsAMailTwice,
    CountsBeforeTheStart,
    CountsAnyText,
    CountsOneLanguage,
    CountsAnswersAsClicks,
    CountsWhatComesLate,
    ForgetsAnEarlyClick,
    HearsEveryProject,
    DoesNotWait,
    WaitsForTheLastMail,
    ChangesItsResult,
    ForgetsTheWords,
    OnlySaysStopped,
    StopsAResult,
    GoesOnAfterTheStop,
    WaitsForPages,
    AddsWhatIsTold,
    TakesOldCounts,
    LooksOnlyWhenRead,
    CountsNobodyAsShown,
    TakesAnyCounts,
}

const FAULTS: [Fault; 38] = [
    Fault::MakesAnotherOne,
    Fault::SharesItsKeys,
    Fault::TakesTheSecondStart,
    Fault::TakesTextsOfOthers,
    Fault::TakesOneText,
    Fault::KeepsWhatStarted,
    Fault::KeepsTheStop,
    Fault::KeepsWhatWasTold,
    Fault::PicksAnew,
    Fault::PicksOneText,
    Fault::PicksMoreOfTheFirst,
    Fault::PicksTheSameInEach,
    Fault::PicksTheFirstAfterTheEnd,
    Fault::PicksInAnyOrder,
    Fault::PicksForAnyNumber,
    Fault::ReadsInAnyOrder,
    Fault::ReadsAnyNumber,
    Fault::CountsAMailTwice,
    Fault::CountsBeforeTheStart,
    Fault::CountsAnyText,
    Fault::CountsOneLanguage,
    Fault::CountsAnswersAsClicks,
    Fault::CountsWhatComesLate,
    Fault::ForgetsAnEarlyClick,
    Fault::HearsEveryProject,
    Fault::DoesNotWait,
    Fault::WaitsForTheLastMail,
    Fault::ChangesItsResult,
    Fault::ForgetsTheWords,
    Fault::OnlySaysStopped,
    Fault::StopsAResult,
    Fault::GoesOnAfterTheStop,
    Fault::WaitsForPages,
    Fault::AddsWhatIsTold,
    Fault::TakesOldCounts,
    Fault::LooksOnlyWhenRead,
    Fault::CountsNobodyAsShown,
    Fault::TakesAnyCounts,
];

/// What the careless one remembers of its own.
struct Remembers {
    now: OffsetDateTime,
    projects: u64,
    /// How often something was asked.
    asked: u64,
    /// When the last mail went out.
    last: OffsetDateTime,
    sent: Vec<Uuid>,
    /// The versions that are compared.
    compared: Vec<VersionId>,
    started: Vec<(String, ComparisonStands)>,
    stopped: Vec<ComparisonId>,
    told: Option<TellCounts>,
}

struct Careless {
    inner: FakeComparisons,
    fault: Fault,
    remembers: Mutex<Remembers>,
}

/// A handle for the service of a bench that is asked by many.
struct Service(Arc<Careless>);

struct CarelessBench(Arc<Careless>);

impl CarelessBench {
    fn new(fault: Fault) -> Self {
        Self(Arc::new(Careless {
            inner: FakeComparisons::default(),
            fault,
            remembers: Mutex::new(Remembers {
                now: TEST_NOW,
                projects: 0,
                asked: 0,
                last: TEST_NOW,
                sent: Vec::new(),
                compared: Vec::new(),
                started: Vec::new(),
                stopped: Vec::new(),
                told: None,
            }),
        }))
    }
}

/// Lets a call work in a transaction of its own, which stays whatever happens to the one of the caller.
macro_rules! in_its_own {
    ($inner:expr, $method:ident($call:expr, $asked:expr)) => {{
        let own = FakeTransaction::begin();
        let answer = $inner.$method($call, &own, $asked).await;
        own.keep();
        answer
    }};
}

impl Careless {
    fn has(&self, fault: Fault) -> bool {
        self.fault == fault
    }

    fn remembers(&self) -> std::sync::MutexGuard<'_, Remembers> {
        self.remembers.lock().expect("a free lock")
    }

    /// Where the careless one looks, instead of where it was asked.
    fn place(&self, method: Method, call: &Call, project: &mut ProjectId) -> Call {
        if self.has(Fault::FromAnotherProject(method)) {
            *project = FIRST;
        }
        if self.has(Fault::FromAnotherWorkspace(method)) {
            return ever_pinler_test_utils::call_in(&two_workspaces()[0]);
        }
        call.clone()
    }

    /// How a comparison stands for the careless one.
    fn stands(&self, mut one: ComparisonStands) -> ComparisonStands {
        let remembers = self.remembers();
        let has_result = one.state.goes_on().is_some();
        let early = ComparisonState::TooEarly { looks_on: None };
        match self.fault {
            Fault::ForgetsTheWords => one.words.clear(),
            Fault::WaitsForTheLastMail
                if has_result && remembers.now < remembers.last + Duration::days(2) =>
            {
                one.state = early;
            }
            Fault::ChangesItsResult if has_result && remembers.sent.len() > 60 => {
                one.state = ComparisonState::NoDifference;
            }
            Fault::GoesOnAfterTheStop if one.state == ComparisonState::Stopped => {
                one.state = early;
            }
            Fault::WaitsForPages if has_result && one.measure == Measure::FilledIn => {
                one.state = early;
            }
            Fault::CountsNobodyAsShown
                if one.state == ComparisonState::Waits && remembers.told.is_some() =>
            {
                one.state = early;
            }
            _ => {}
        }
        one
    }

    fn picks(&self, asked: &PickTexts, letters: Vec<Letter>) -> Vec<Letter> {
        let mut remembers = self.remembers();
        remembers.asked += 1;
        let first = letters.first().copied().unwrap_or(Letter::A);
        let odd = |getter: &Getter| match getter {
            Getter::Contact(id) => id.0.as_u128() % 2 == 1,
            Getter::Showing(id) => id.as_u128() % 2 == 1,
        };
        let by_getter = |getter| if odd(getter) { Letter::B } else { Letter::A };
        let pairs = letters.iter().zip(&asked.getters);
        match self.fault {
            Fault::PicksAnew if remembers.asked.is_multiple_of(2) => {
                letters.iter().rev().copied().collect()
            }
            Fault::PicksOneText => vec![first; letters.len()],
            Fault::PicksMoreOfTheFirst => pairs
                .map(|(one, getter)| if odd(getter) { Letter::A } else { *one })
                .collect(),
            Fault::PicksTheSameInEach => asked.getters.iter().map(by_getter).collect(),
            Fault::PicksTheFirstAfterTheEnd if remembers.stopped.contains(&asked.comparison) => {
                vec![Letter::A; letters.len()]
            }
            Fault::PicksInAnyOrder => {
                let mut letters = letters;
                letters.sort_unstable();
                letters
            }
            _ => letters,
        }
    }

    /// What is told as the careless one hears it.
    fn hears(&self, told: &mut TellCounts) {
        let mut remembers = self.remembers();
        let before = remembers.told.clone();
        match (self.fault, before) {
            (Fault::AddsWhatIsTold, Some(before)) => {
                for (now, before) in told.counts.iter_mut().zip(&before.counts) {
                    now.got += before.got;
                    now.did += before.did;
                }
            }
            (Fault::TakesOldCounts, Some(before)) => {
                told.counted_at = before.counted_at + Duration::SECOND;
            }
            _ => {}
        }
        remembers.told = Some(told.clone());
    }
}

#[async_trait]
impl TemplateComparisons for Service {
    async fn start(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: StartComparison,
    ) -> Answer<Result<ComparisonStands, Problem>> {
        let one = &self.0;
        let (key, wanted) = (asked.key.clone(), asked.measure);
        let first = {
            let mut remembers = one.remembers();
            remembers.asked += 1;
            if one.has(Fault::MakesAnotherOne) {
                asked.key = format!("{key}:{}", remembers.asked);
            }
            if let Compared::Mails(texts) = &mut asked.compared {
                if one.has(Fault::CountsOneLanguage) {
                    for text in texts.iter_mut() {
                        text.truncate(1);
                    }
                }
                remembers.compared.extend(texts.iter().flatten());
            }
            let known = remembers.started.iter().find(|(known, _)| *known == key);
            known.map(|(_, stands)| stands.clone())
        };
        if let (Fault::SharesItsKeys, Some(first)) = (one.fault, &first) {
            return Ok(Ok(first.clone()));
        }
        let started = if one.has(Fault::KeepsWhatStarted) {
            in_its_own!(one.inner, start(call, asked))?
        } else {
            one.inner.start(call, transaction, asked).await?
        };
        match started {
            Ok(mut stands) => {
                if one.has(Fault::TakesTheSecondStart) {
                    stands.measure = wanted;
                }
                one.remembers().started.push((key, stands.clone()));
                Ok(Ok(one.stands(stands)))
            }
            Err(problem) => {
                let is_taken = match one.fault {
                    Fault::TakesTextsOfOthers => problem.status == 404,
                    Fault::TakesOneText => problem.code == "validation_failed",
                    _ => false,
                };
                let first = one.remembers().started[0].1.clone();
                Ok(if is_taken { Ok(first) } else { Err(problem) })
            }
        }
    }

    async fn stop(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: StopComparison,
    ) -> Answer<Result<ComparisonStands, Problem>> {
        let one = &self.0;
        let call = &one.place(Method::Stop, call, &mut asked.project);
        one.remembers().stopped.push(asked.comparison);
        if one.has(Fault::OnlySaysStopped) {
            let read = ReadComparisons {
                project: asked.project,
                comparisons: vec![asked.comparison],
            };
            let mut stands = one.inner.read(call, read).await?;
            if let Some(mut stands) = stands.pop() {
                stands.state = ComparisonState::Stopped;
                return Ok(Ok(stands));
            }
        }
        let stopped = if one.has(Fault::KeepsTheStop) {
            in_its_own!(one.inner, stop(call, asked))?
        } else {
            one.inner.stop(call, transaction, asked).await?
        };
        Ok(stopped.map(|stands| {
            let mut stands = one.stands(stands);
            if one.has(Fault::StopsAResult) {
                stands.state = ComparisonState::Stopped;
            }
            stands
        }))
    }

    async fn pick(
        &self,
        call: &Call,
        mut asked: PickTexts,
    ) -> Answer<Result<Vec<Letter>, Problem>> {
        let one = &self.0;
        let call = &one.place(Method::Pick, call, &mut asked.project);
        if one.has(Fault::PicksForAnyNumber) {
            asked.getters.truncate(100);
        }
        let picked = one.inner.pick(call, asked.clone()).await?;
        Ok(picked.map(|letters| one.picks(&asked, letters)))
    }

    async fn read(&self, call: &Call, mut asked: ReadComparisons) -> Answer<Vec<ComparisonStands>> {
        let one = &self.0;
        let call = &one.place(Method::Read, call, &mut asked.project);
        match one.fault {
            Fault::ReadsInAnyOrder => asked.comparisons.reverse(),
            Fault::ReadsAnyNumber => asked.comparisons.truncate(1),
            Fault::DoesNotWait => {
                let now = one.remembers().now;
                one.inner.turn_to(now + Duration::days(2));
            }
            Fault::LooksOnlyWhenRead => {
                let told = one.remembers().told.take();
                if let Some(told) = told {
                    let told = in_its_own!(one.inner, tell(call, told));
                    told.expect("an answer").expect("told");
                }
            }
            _ => {}
        }
        let read = one.inner.read(call, asked).await?;
        Ok(read.into_iter().map(|stands| one.stands(stands)).collect())
    }

    async fn tell(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut told: TellCounts,
    ) -> Answer<Result<(), Problem>> {
        let one = &self.0;
        let call = &one.place(Method::Tell, call, &mut told.project);
        one.hears(&mut told);
        let is_first = told.project == FIRST;
        if one.has(Fault::LooksOnlyWhenRead) && is_first && told.counts.len() == 2 {
            return Ok(Ok(()));
        }
        let answer = if one.has(Fault::KeepsWhatWasTold) {
            in_its_own!(one.inner, tell(call, told))
        } else {
            one.inner.tell(call, transaction, told).await
        };
        match answer {
            Err(_) if one.has(Fault::TakesAnyCounts) => Ok(Ok(())),
            Err(mistake) => Err::<_, CallError>(mistake),
            told => told,
        }
    }
}

#[async_trait]
impl Transactions for CarelessBench {
    type Transaction = FakeTransaction;

    async fn begin(&self, workspace: WorkspaceId) -> FakeTransaction {
        FakeTransactions.begin(workspace).await
    }

    async fn keep(&self, transaction: FakeTransaction) {
        FakeTransactions.keep(transaction).await;
    }

    async fn undo(&self, transaction: FakeTransaction) {
        FakeTransactions.undo(transaction).await;
    }
}

#[async_trait]
impl Bench for CarelessBench {
    fn comparisons(&self) -> Arc<dyn TemplateComparisons> {
        Arc::new(Service(self.0.clone()))
    }

    fn turn_to(&self, now: OffsetDateTime) {
        self.0.remembers().now = now;
        self.0.inner.turn_to(now);
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        let mut remembers = self.0.remembers();
        remembers.projects += 1;
        ProjectId(CountedIds::nth(remembers.projects))
    }

    async fn add_version(&self, workspace: &Workspace, project: ProjectId) -> VersionId {
        self.0.inner.add_version(workspace.id, project)
    }

    async fn sent(&self, (workspace, mut project): (&Workspace, ProjectId), mut mail: SentMail) {
        let one = &self.0;
        let mut remembers = one.remembers();
        match one.fault {
            Fault::CountsAMailTwice if remembers.sent.contains(&mail.message) => {
                let count = u64::try_from(remembers.sent.len()).expect("a few");
                mail.message = CountedIds::nth(0xFFF_0000 + count);
            }
            Fault::CountsBeforeTheStart => mail.at = mail.at.max(TEST_NOW),
            Fault::CountsAnyText if !remembers.compared.contains(&mail.version) => {
                mail.version = remembers.compared[0];
            }
            Fault::HearsEveryProject => project = FIRST,
            _ => {}
        }
        remembers.sent.push(mail.message);
        remembers.last = remembers.last.max(mail.at);
        let place = (workspace.id, project);
        one.inner
            .sent(place.0, place.1, mail.message, mail.version, mail.at);
    }

    async fn did(
        &self,
        (workspace, mut project): (&Workspace, ProjectId),
        message: Uuid,
        mut measure: Measure,
        mut at: OffsetDateTime,
    ) {
        let one = &self.0;
        match one.fault {
            Fault::CountsAnswersAsClicks => measure = Measure::Clicked,
            Fault::CountsWhatComesLate => at = at.min(TEST_NOW + Duration::days(1)),
            Fault::ForgetsAnEarlyClick if !one.remembers().sent.contains(&message) => return,
            Fault::HearsEveryProject => project = FIRST,
            _ => {}
        }
        one.inner.did(workspace.id, project, message, measure, at);
    }
}

async fn hold(fault: Fault) {
    let bench = || CarelessBench::new(fault);
    conformance::starting(&bench()).await;
    conformance::dividing(&bench()).await;
    conformance::counting(&bench()).await;
    conformance::going_on(&bench()).await;
    conformance::stopping(&bench()).await;
    conformance::telling(&bench()).await;
    conformance::keeping_apart(&bench()).await;
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    hold(Fault::None).await;
}

#[tokio::test]
async fn the_suite_notices_each_planted_mistake() {
    let mut faults = FAULTS.to_vec();
    faults.extend(METHODS.map(Fault::FromAnotherProject));
    faults.extend(METHODS.map(Fault::FromAnotherWorkspace));
    let mut unnoticed = Vec::new();
    for fault in faults {
        if tokio::spawn(hold(fault)).await.is_ok() {
            unnoticed.push(fault);
        }
    }
    assert_eq!(unnoticed, []);
}
