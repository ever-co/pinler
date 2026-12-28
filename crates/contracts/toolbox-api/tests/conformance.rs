// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite, and the suite notices each fault planted into it.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, call_in, two_workspaces};
use ever_pinler_toolbox_api::testing::conformance::{self, Bench, Unanswered};
use ever_pinler_toolbox_api::testing::{FakeToolbox, MadeUpAnswer, input_of};
use ever_pinler_toolbox_api::{
    AskPrice, JobPrice, JobRun, MAX_READ, PeopleSearch, ReadRuns, RunFinished, RunState, StartRun,
    ToolboxJobs, without_fields,
};
use time::Duration;

/// A name that no job of the suite gives.
const NO_FIELD: &str = "sight";

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    SaysFreeForUnknown,
    ForgetsThatItWaits,
    PricesPeople,
    PaysForAPrice,
    IgnoresTheSwitch,
    TakesAnyInput,
    TakesAnyPrice,
    IgnoresTheBudget,
    PaysForTheSameKey,
    SharesItsKeys,
    TakesAnyKey,
    TakesTheKeyForSomethingElse,
    RefusesWhatWasPaid,
    KeepsTheKeyOfARefusal,
    ForgetsTheProject,
    ForgetsWhatFor,
    ForgetsTheSite,
    CallsNothingAFailure,
    SaysTheLostIsKnown,
    TriesTheLostAgain,
    LetsGoOfTheLost,
    TellsTwice,
    TellsNobody,
    ShowsEveryProject,
    ShowsEveryWorkspace,
    TakesAnyNumber,
    TurnsTheOrderAround,
    KeepsPeopleLonger,
    IsOnFromTheStart,
    HidesThePurpose,
    ForgetsAnErasedKey,
    HidesTheErased,
    KeepsWhatWasFound,
    ForgetsTheCost,
    ErasesTheOthersToo,
    TellsAnEndAgain,
    ComparesWhatIsGone,
    TakesAnErasedKeyForAnything,
    KeepsThePerson,
    ErasesEverybody,
    ErasesThePersonElsewhere,
    WritesTheLateAnswer,
    TellsTheLateAnswer,
    EndsAtALostQuestion,
    EndsAtTooManyQuestions,
    WaitsForEver,
    SaysTheLateIsKnown,
    LetsGoOfTheLate,
    LeavesOutAnyName,
    KeepsWhatIsLeftOut,
    ShowsItWhenReadAgain,
    TakesTheKeyForOtherFields,
}

impl Fault {
    const ALL: [Self; 52] = [
        Self::SaysFreeForUnknown,
        Self::ForgetsThatItWaits,
        Self::PricesPeople,
        Self::PaysForAPrice,
        Self::IgnoresTheSwitch,
        Self::TakesAnyInput,
        Self::TakesAnyPrice,
        Self::IgnoresTheBudget,
        Self::PaysForTheSameKey,
        Self::SharesItsKeys,
        Self::TakesAnyKey,
        Self::TakesTheKeyForSomethingElse,
        Self::RefusesWhatWasPaid,
        Self::KeepsTheKeyOfARefusal,
        Self::ForgetsTheProject,
        Self::ForgetsWhatFor,
        Self::ForgetsTheSite,
        Self::CallsNothingAFailure,
        Self::SaysTheLostIsKnown,
        Self::TriesTheLostAgain,
        Self::LetsGoOfTheLost,
        Self::TellsTwice,
        Self::TellsNobody,
        Self::ShowsEveryProject,
        Self::ShowsEveryWorkspace,
        Self::TakesAnyNumber,
        Self::TurnsTheOrderAround,
        Self::KeepsPeopleLonger,
        Self::IsOnFromTheStart,
        Self::HidesThePurpose,
        Self::ForgetsAnErasedKey,
        Self::HidesTheErased,
        Self::KeepsWhatWasFound,
        Self::ForgetsTheCost,
        Self::ErasesTheOthersToo,
        Self::TellsAnEndAgain,
        Self::ComparesWhatIsGone,
        Self::TakesAnErasedKeyForAnything,
        Self::KeepsThePerson,
        Self::ErasesEverybody,
        Self::ErasesThePersonElsewhere,
        Self::WritesTheLateAnswer,
        Self::TellsTheLateAnswer,
        Self::EndsAtALostQuestion,
        Self::EndsAtTooManyQuestions,
        Self::WaitsForEver,
        Self::SaysTheLateIsKnown,
        Self::LetsGoOfTheLate,
        Self::LeavesOutAnyName,
        Self::KeepsWhatIsLeftOut,
        Self::ShowsItWhenReadAgain,
        Self::TakesTheKeyForOtherFields,
    ];
}

/// The fake with at most one fault.
#[derive(Clone)]
struct Toolbox {
    inner: FakeToolbox,
    fault: Option<Fault>,
    projects: Arc<Mutex<Vec<ProjectId>>>,
    /// Every run it gave, and every refusal, by its key.
    given: Arc<Mutex<Vec<JobRun>>>,
    refused: Arc<Mutex<Vec<(String, Problem)>>>,
    /// Calls to a service that the fake did not make.
    more_calls: Arc<AtomicU32>,
    /// Whether the time of the runs was over once.
    is_over: Arc<AtomicBool>,
}

impl Toolbox {
    fn new(fault: Option<Fault>) -> Self {
        let inner = FakeToolbox::default();
        if fault == Some(Fault::LetsGoOfTheLost) {
            let mut tool = inner.tool("site.text.read").expect("its tool");
            tool.answer = MadeUpAnswer::Failed {
                code: "outcome_unknown".to_owned(),
                message: "The service did not answer in time. It may have done the work, so the run was not tried again.".to_owned(),
            };
            inner.set_tool("site.text.read", Some(tool));
        }
        Self {
            inner,
            fault,
            projects: Arc::default(),
            given: Arc::default(),
            refused: Arc::default(),
            more_calls: Arc::default(),
            is_over: Arc::default(),
        }
    }

    fn has(&self, fault: Fault) -> bool {
        self.fault == Some(fault)
    }

    fn call_once_more(&self) {
        self.more_calls.fetch_add(1, Ordering::Relaxed);
    }

    /// Turns people search on, and gives back what it was.
    async fn turn_on(&self, call: &Call) -> (WorkspaceId, PeopleSearch) {
        let workspace = call.scope().expect("a workspace").workspace();
        let was = self.inner.people_search(call, Nothing {}).await;
        self.inner.set_people_search(workspace, Some("for nothing"));
        (workspace, was.expect("an answer"))
    }

    fn turn_back(&self, (workspace, was): (WorkspaceId, PeopleSearch)) {
        let purpose = was.purpose.as_deref();
        self.inner.set_people_search(workspace, purpose);
    }

    /// The run of a key, while it is read in this project.
    async fn run_of(&self, call: &Call, start: &StartRun) -> Option<JobRun> {
        let ask = ReadRuns {
            project: start.project,
            ids: Vec::new(),
            keys: vec![start.key.clone()],
        };
        let runs = self.inner.read(call, ask).await;
        runs.expect("an answer").into_iter().next()
    }

    async fn is_erased(&self, call: &Call, start: &StartRun) -> bool {
        let run = self.run_of(call, start).await;
        run.is_some_and(|run| run.state == RunState::Erased)
    }

    /// The start with its fault, or the answer that is given in its place.
    async fn spoil(
        &self,
        call: &Call,
        start: &mut StartRun,
    ) -> Option<Answer<Result<JobRun, Problem>>> {
        match self.fault? {
            Fault::TakesAnyPrice => start.most_usd = None,
            Fault::PaysForTheSameKey => {
                let count = self.given.lock().expect("a lock").len();
                start.key = format!("{}:{count}", start.key);
            }
            Fault::TakesAnyKey if start.key.is_empty() => "unnamed".clone_into(&mut start.key),
            Fault::SharesItsKeys => {
                let given = self.given.lock().expect("a lock");
                let found = given.iter().find(|run| run.key == start.key);
                return found.map(|run| Ok(Ok(run.clone())));
            }
            Fault::RefusesWhatWasPaid => {
                let ask = AskPrice {
                    project: start.project,
                    job: start.job.clone(),
                    input: start.input.clone(),
                };
                let priced = self.inner.price(call, ask).await;
                return priced.expect("an answer").err().map(|no| Ok(Err(no)));
            }
            Fault::ForgetsAnErasedKey if self.is_erased(call, start).await => {
                start.key = format!("{}:again", start.key);
            }
            Fault::KeepsTheKeyOfARefusal => {
                let refused = self.refused.lock().expect("a lock");
                let found = refused.iter().find(|(key, _)| *key == start.key);
                return found.map(|(_, problem)| Ok(Err(problem.clone())));
            }
            Fault::LeavesOutAnyName => {
                start.leave_out.remove(NO_FIELD);
            }
            Fault::KeepsWhatIsLeftOut | Fault::ShowsItWhenReadAgain
                if !start.leave_out.contains(NO_FIELD) =>
            {
                start.leave_out.clear();
            }
            Fault::TakesTheKeyForOtherFields => {
                let workspace = call.scope().expect("a workspace").workspace();
                let started = self.inner.started(workspace).into_iter();
                if let Some(first) = started.rev().find(|first| first.key == start.key) {
                    start.leave_out = first.leave_out;
                }
            }
            _ => {}
        }
        None
    }

    fn change(&self, run: &mut JobRun) {
        match self.fault {
            Some(Fault::ForgetsTheProject) => run.project = ProjectId(CountedIds::nth(0xBAD)),
            Some(Fault::ForgetsWhatFor) => run.what_for.id = CountedIds::nth(0xBAD),
            Some(Fault::ForgetsTheSite) => run.tool.host.clear(),
            Some(Fault::CallsNothingAFailure) if run.state == RunState::Nothing => {
                run.state = RunState::Failed;
            }
            Some(Fault::KeepsPeopleLonger) if run.personal => {
                run.keep_until += Duration::days(60);
            }
            Some(Fault::ForgetsTheCost) if run.state == RunState::Erased => run.cost_usd = None,
            Some(Fault::WritesTheLateAnswer) if run.state == RunState::Erased => {
                run.result = Some("ines@example.com".into());
            }
            Some(Fault::LetsGoOfTheLost | Fault::SaysTheLostIsKnown) => {
                let is_known = self.has(Fault::SaysTheLostIsKnown);
                let failure = run.failure.as_mut();
                if let Some(lost) = failure.filter(|why| why.code == "outcome_unknown") {
                    lost.outcome_known = is_known;
                }
            }
            Some(Fault::SaysTheLateIsKnown) => {
                let failure = run.failure.as_mut();
                if let Some(late) = failure.filter(|why| why.code == "too_long") {
                    late.outcome_known = true;
                }
            }
            Some(Fault::TriesTheLostAgain) => {
                let failure = run.failure.as_ref();
                if failure.is_some_and(|why| !why.outcome_known) {
                    self.call_once_more();
                }
            }
            _ => {}
        }
    }
}

#[async_trait]
impl ToolboxJobs for Toolbox {
    async fn price(&self, call: &Call, ask: AskPrice) -> Answer<Result<JobPrice, Problem>> {
        if self.has(Fault::PaysForAPrice) {
            self.call_once_more();
        }
        if self.has(Fault::PricesPeople) {
            let was = self.turn_on(call).await;
            let answer = self.inner.price(call, ask).await;
            self.turn_back(was);
            return answer;
        }
        let answer = self.inner.price(call, ask).await?;
        Ok(answer.map(|mut price| {
            if self.has(Fault::SaysFreeForUnknown) {
                price.most_usd = price.most_usd.or(Some(0.0));
            }
            if self.has(Fault::ForgetsThatItWaits) {
                price.waits = false;
            }
            price
        }))
    }

    async fn run(&self, call: &Call, start: StartRun) -> Answer<Result<JobRun, Problem>> {
        let key = start.key.clone();
        let mut asked = start.clone();
        if let Some(answer) = self.spoil(call, &mut asked).await {
            return answer;
        }
        let answer = if self.has(Fault::IgnoresTheSwitch) {
            let was = self.turn_on(call).await;
            let answer = self.inner.run(call, asked).await;
            self.turn_back(was);
            answer
        } else {
            self.inner.run(call, asked).await
        };
        let takes_any = self.has(Fault::TakesTheKeyForSomethingElse)
            || self.has(Fault::TakesAnErasedKeyForAnything) && self.is_erased(call, &start).await;
        if takes_any && answer.is_err() {
            let first = self.run_of(call, &start).await;
            return first.map_or(answer, |run| Ok(Ok(run)));
        }
        if self.has(Fault::ComparesWhatIsGone)
            && !start.input.is_empty()
            && self.is_erased(call, &start).await
        {
            return Err(CallError::permanent("key_in_use", "another input"));
        }
        match answer? {
            Ok(mut run) => {
                run.key = key;
                if self.has(Fault::ShowsItWhenReadAgain) {
                    let cut = |result| without_fields(result, &start.leave_out);
                    run.result = run.result.map(cut);
                }
                self.change(&mut run);
                self.given.lock().expect("a lock").push(run.clone());
                Ok(Ok(run))
            }
            Err(problem) if self.has(Fault::TakesAnyInput) && problem.status == 400 => {
                let input = input_of(&start.job);
                self.inner.run(call, StartRun { input, ..start }).await
            }
            Err(problem) => {
                let refusal = (key, problem.clone());
                self.refused.lock().expect("a lock").push(refusal);
                Ok(Err(problem))
            }
        }
    }

    async fn read(&self, call: &Call, mut ask: ReadRuns) -> Answer<Vec<JobRun>> {
        if self.has(Fault::TakesAnyNumber) {
            ask.keys.truncate(MAX_READ);
        }
        let mut runs = Vec::new();
        if self.has(Fault::ShowsEveryProject) {
            let projects = self.projects.lock().expect("a lock").clone();
            for project in projects {
                let ask = ReadRuns {
                    project,
                    ..ask.clone()
                };
                runs.extend(self.inner.read(call, ask).await?);
            }
        } else if self.has(Fault::ShowsEveryWorkspace) {
            for workspace in two_workspaces() {
                let call = call_in(&workspace);
                runs.extend(self.inner.read(&call, ask.clone()).await?);
            }
        } else {
            runs = self.inner.read(call, ask).await?;
        }
        if self.has(Fault::TurnsTheOrderAround) {
            runs.reverse();
        }
        if self.has(Fault::HidesTheErased) {
            runs.retain(|run| run.state != RunState::Erased);
        }
        for run in &mut runs {
            self.change(run);
        }
        Ok(runs)
    }

    async fn people_search(&self, call: &Call, nothing: Nothing) -> Answer<PeopleSearch> {
        let mut search = self.inner.people_search(call, nothing).await?;
        if self.has(Fault::IsOnFromTheStart) {
            search.on = true;
        }
        if self.has(Fault::HidesThePurpose) {
            search.purpose = None;
        }
        Ok(search)
    }
}

#[async_trait]
impl Bench for Toolbox {
    fn toolbox(&self) -> Arc<dyn ToolboxJobs> {
        Arc::new(self.clone())
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        let mut projects = self.projects.lock().expect("a lock");
        let count = u64::try_from(projects.len()).expect("a few");
        let project = ProjectId(CountedIds::nth(0x9A0_0000 + count));
        projects.push(project);
        project
    }

    fn actor(&self) -> Actor {
        Actor::Person(PersonId(CountedIds::nth(1)))
    }

    async fn set_people_search(&self, workspace: &Workspace, purpose: Option<&str>) {
        self.inner.set_people_search(workspace.id, purpose);
    }

    async fn set_budget(&self, workspace: &Workspace, month_usd: f64) {
        if !self.has(Fault::IgnoresTheBudget) {
            self.inner.set_budget(workspace.id, Some(month_usd));
        }
    }

    async fn finish(&self, workspace: &Workspace) {
        self.inner.finish(workspace.id);
    }

    async fn ask_in_vain(&self, workspace: &Workspace, gets: Unanswered) {
        let ends = match gets {
            Unanswered::Lost => Fault::EndsAtALostQuestion,
            Unanswered::TooMany => Fault::EndsAtTooManyQuestions,
        };
        if self.has(ends) {
            self.inner.run_out_of_time(workspace.id);
        }
    }

    async fn run_out_of_time(&self, workspace: &Workspace) {
        if !self.has(Fault::WaitsForEver) {
            self.inner.run_out_of_time(workspace.id);
        }
        if self.has(Fault::LetsGoOfTheLate) {
            self.inner.set_budget(workspace.id, None);
        }
    }

    async fn time_is_over(&self, workspace: &Workspace) {
        self.is_over.store(true, Ordering::Relaxed);
        if self.has(Fault::ErasesTheOthersToo) {
            for one in two_workspaces() {
                self.inner.time_is_over(one.id);
            }
        } else if !self.has(Fault::KeepsWhatWasFound) {
            self.inner.time_is_over(workspace.id);
        }
    }

    async fn erase_person(&self, workspace: &Workspace, person: &RecordRef) {
        match self.fault {
            Some(Fault::KeepsThePerson) => {}
            Some(Fault::ErasesEverybody) => self.inner.time_is_over(workspace.id),
            Some(Fault::ErasesThePersonElsewhere) => {
                for one in two_workspaces() {
                    self.inner.erase_person(one.id, person);
                }
            }
            _ => self.inner.erase_person(workspace.id, person),
        }
    }

    async fn calls(&self, workspace: &Workspace) -> u32 {
        self.inner.calls(workspace.id) + self.more_calls.load(Ordering::Relaxed)
    }

    async fn finished(&self, workspace: &Workspace) -> Vec<RunFinished> {
        let finished = self.inner.finished(workspace.id);
        match self.fault {
            Some(Fault::TellsNobody) => Vec::new(),
            Some(Fault::TellsTwice) => [finished.clone(), finished].concat(),
            Some(Fault::TellsAnEndAgain) if self.is_over.load(Ordering::Relaxed) => {
                [finished.clone(), finished].concat()
            }
            Some(Fault::TellsTheLateAnswer) => {
                let tell = |mut one: RunFinished| {
                    if one.state == RunState::Erased {
                        one.state = RunState::Found;
                    }
                    one
                };
                finished.into_iter().map(tell).collect()
            }
            _ => finished,
        }
    }
}

async fn hold(fault: Option<Fault>) {
    let bench = || Toolbox::new(fault);
    conformance::pricing(&bench()).await;
    conformance::refusing(&bench()).await;
    conformance::running(&bench()).await;
    conformance::repeating(&bench()).await;
    conformance::waiting(&bench()).await;
    conformance::losing(&bench()).await;
    conformance::asking_about_work(&bench()).await;
    conformance::running_out_of_time(&bench()).await;
    conformance::reading(&bench()).await;
    conformance::leaving_out(&bench()).await;
    conformance::looking_for_people(&bench()).await;
    conformance::budgeting(&bench()).await;
    conformance::erasing(&bench()).await;
    conformance::erasing_a_person(&bench()).await;
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    hold(None).await;
}

#[tokio::test]
async fn the_suite_notices_each_planted_mistake() {
    let mut unnoticed = Vec::new();
    for fault in Fault::ALL {
        if tokio::spawn(hold(Some(fault))).await.is_ok() {
            unnoticed.push(fault);
        }
    }
    assert_eq!(unnoticed, []);
}
