// SPDX-License-Identifier: Apache-2.0
//! The fake of the runs passes the suite, and the suite notices each fault planted into it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use ever_pinler_agents_api::testing::{
    FakeRuns, Prepared, RunsBench, keeping_apart, pricing, reading, refusing, showing_a_plan,
    starting, stopping, undoing,
};
use ever_pinler_agents_api::{
    AskPlan, AskPrice, AssistantRuns, Ended, PlanId, PlanShown, ReadRuns, RunPrice, RunRead,
    RunResult, RunState, StartRun, StartedRun, StopRun, StoppedRun,
};
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{AssistantId, AssistantRunId, ContactId, WorkspaceId};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, Transactions, call_in};

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    CountsAnUnknownPriceAsNothing,
    StartsOnceMoreForAKey,
    NeverSaysAgain,
    TakesAnythingUnderAKey,
    KeepsWhatIsUndone,
    StartsAfter(&'static str),
    ReadsInItsOwnOrder,
    ForgetsWhatCame,
    ReadsAnyNumber,
    StopsWhatIsOver,
    SaysEveryPlanIsApproved,
    ForgetsAStepInTheSum,
    MixesProjects,
    MixesWorkspaces,
}

type Place = (Workspace, ProjectId);

struct Runs {
    inner: FakeRuns,
    fault: Fault,
    places: Mutex<Vec<Place>>,
    made: AtomicU64,
}

impl Runs {
    fn next(&self) -> uuid::Uuid {
        CountedIds::nth(self.made.fetch_add(1, Ordering::SeqCst) + 0x1000)
    }

    /// Where this implementation looks for something: in the place that is asked, or with the fault in others too.
    fn looks_at(&self, call: &Call, project: ProjectId) -> Vec<(Call, ProjectId)> {
        let here = vec![(call.clone(), project)];
        let Ok(scope) = call.scope() else {
            return here;
        };
        let places = self.places.lock().unwrap_or_else(PoisonError::into_inner);
        let others = places.iter().filter(|(workspace, _)| match self.fault {
            Fault::MixesProjects => workspace.id == scope.workspace(),
            Fault::MixesWorkspaces => workspace.id != scope.workspace(),
            _ => false,
        });
        let others = others.map(|(workspace, project)| (call_in(workspace), *project));
        here.into_iter().chain(others).collect()
    }
}

#[async_trait]
impl AssistantRuns for Runs {
    async fn price(&self, call: &Call, asked: AskPrice) -> Answer<Result<RunPrice, Problem>> {
        let mut answer = self.inner.price(call, asked).await?;
        for (call, project) in self.looks_at(call, asked.project) {
            if answer.is_err() {
                answer = self
                    .inner
                    .price(&call, AskPrice { project, ..asked })
                    .await?;
            }
        }
        if self.fault == Fault::CountsAnUnknownPriceAsNothing {
            let known = |price: RunPrice| RunPrice {
                most_micros: Some(price.most_micros.unwrap_or(0)),
            };
            return Ok(answer.map(known));
        }
        Ok(answer)
    }

    async fn start(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: StartRun,
    ) -> Answer<Result<StartedRun, Problem>> {
        if self.fault == Fault::StartsOnceMoreForAKey {
            asked.key = format!("{}:{}", asked.key, self.next());
        }
        if self.fault == Fault::KeepsWhatIsUndone {
            let own = FakeTransaction::begin();
            let started = self.inner.start(call, &own, asked).await;
            own.keep();
            return started;
        }
        let run = AssistantRunId(self.next());
        let started = self.inner.start(call, transaction, asked).await;
        match (self.fault, started) {
            (Fault::NeverSaysAgain, Ok(Ok(started))) => Ok(Ok(StartedRun {
                again: false,
                ..started
            })),
            (Fault::TakesAnythingUnderAKey, Err(_)) => Ok(Ok(StartedRun { run, again: true })),
            (Fault::StartsAfter(code), Ok(Err(refused))) if refused.code == code => {
                Ok(Ok(StartedRun { run, again: false }))
            }
            (_, started) => started,
        }
    }

    async fn read(&self, call: &Call, mut asked: ReadRuns) -> Answer<Vec<RunRead>> {
        match self.fault {
            Fault::ReadsInItsOwnOrder => asked.runs.sort_unstable(),
            Fault::ReadsAnyNumber => asked.runs.truncate(1),
            _ => {}
        }
        let mut read = Vec::new();
        for (call, project) in self.looks_at(call, asked.project) {
            let asked = ReadRuns {
                project,
                ..asked.clone()
            };
            read.extend(self.inner.read(&call, asked).await?);
        }
        if self.fault == Fault::ForgetsWhatCame {
            for run in &mut read {
                run.result = None;
            }
        }
        Ok(read)
    }

    async fn stop(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: StopRun,
    ) -> Answer<Result<StoppedRun, Problem>> {
        let mut answer = self.inner.stop(call, transaction, asked.clone()).await?;
        for (call, project) in self.looks_at(call, asked.project) {
            if answer.is_err() {
                let asked = StopRun {
                    project,
                    ..asked.clone()
                };
                answer = self.inner.stop(&call, transaction, asked).await?;
            }
        }
        if self.fault == Fault::StopsWhatIsOver {
            return Ok(answer.map(|stopped| StoppedRun {
                state: RunState::Stopped,
                ..stopped
            }));
        }
        Ok(answer)
    }

    async fn plan(&self, call: &Call, asked: AskPlan) -> Answer<Result<PlanShown, Problem>> {
        let mut answer = self.inner.plan(call, asked).await?;
        for (call, project) in self.looks_at(call, asked.project) {
            if answer.is_err() {
                answer = self.inner.plan(&call, AskPlan { project, ..asked }).await?;
            }
        }
        Ok(answer.map(|mut plan| {
            match self.fault {
                Fault::SaysEveryPlanIsApproved => plan.approved = true,
                Fault::ForgetsAStepInTheSum => plan.most_micros = plan.most_micros.map(|_| 0),
                _ => {}
            }
            plan
        }))
    }
}

struct FakeBench(Arc<Runs>);

impl FakeBench {
    fn with(fault: Fault) -> Self {
        Self(Arc::new(Runs {
            inner: FakeRuns::default(),
            fault,
            places: Mutex::default(),
            made: AtomicU64::new(0),
        }))
    }
}

#[async_trait]
impl Transactions for FakeBench {
    type Transaction = FakeTransaction;

    async fn begin(&self, _: WorkspaceId) -> FakeTransaction {
        FakeTransaction::begin()
    }

    async fn keep(&self, transaction: FakeTransaction) {
        transaction.keep();
    }

    async fn undo(&self, transaction: FakeTransaction) {
        transaction.undo();
    }
}

#[async_trait]
impl RunsBench for FakeBench {
    fn runs(&self) -> Arc<dyn AssistantRuns> {
        self.0.clone()
    }

    async fn add_project(&self, workspace: &Workspace) -> ProjectId {
        let project = ProjectId(self.0.next());
        let mut places = self.0.places.lock().unwrap_or_else(PoisonError::into_inner);
        places.push((workspace.clone(), project));
        project
    }

    async fn add_person(&self, _: &Workspace, _: ProjectId) -> ContactId {
        ContactId(self.0.next())
    }

    async fn add_assistant(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        prepared: Prepared,
    ) -> (AssistantId, PlanId) {
        let inner = &self.0.inner;
        inner.add_assistant(workspace.id, project, prepared, 300_000)
    }

    async fn finish(
        &self,
        _: &Workspace,
        _: ProjectId,
        run: AssistantRunId,
        ended: Ended,
        result: RunResult,
    ) {
        self.0.inner.finish(run, ended, result);
    }
}

/// Runs every case with this fault, and answers the names of those that failed.
async fn failed(fault: Fault) -> Vec<&'static str> {
    macro_rules! run {
        ($($case:ident),+) => {{
            let mut failed = Vec::new();
            $(
                let bench = FakeBench::with(fault);
                if tokio::spawn(async move { $case(&bench).await }).await.is_err() {
                    failed.push(stringify!($case));
                }
            )+
            failed
        }};
    }
    run!(
        pricing,
        starting,
        undoing,
        refusing,
        reading,
        stopping,
        showing_a_plan,
        keeping_apart
    )
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(failed(Fault::None).await, [] as [&str; 0]);
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let table = [
        (Fault::CountsAnUnknownPriceAsNothing, "pricing"),
        (Fault::StartsOnceMoreForAKey, "starting"),
        (Fault::NeverSaysAgain, "starting"),
        (Fault::TakesAnythingUnderAKey, "starting"),
        (Fault::KeepsWhatIsUndone, "undoing"),
        (Fault::StartsAfter("needs_person"), "refusing"),
        (Fault::StartsAfter("approval_outdated"), "refusing"),
        (Fault::StartsAfter("assistant_paused"), "refusing"),
        (Fault::StartsAfter("price_unknown"), "refusing"),
        (Fault::StartsAfter("validation_failed"), "refusing"),
        (Fault::ReadsInItsOwnOrder, "reading"),
        (Fault::ForgetsWhatCame, "reading"),
        (Fault::ReadsAnyNumber, "reading"),
        (Fault::StopsWhatIsOver, "stopping"),
        (Fault::SaysEveryPlanIsApproved, "showing_a_plan"),
        (Fault::ForgetsAStepInTheSum, "showing_a_plan"),
        (Fault::MixesProjects, "keeping_apart"),
        (Fault::MixesWorkspaces, "keeping_apart"),
    ];
    for (fault, case) in table {
        let failed = failed(fault).await;
        assert!(
            failed.contains(&case),
            "{fault:?} fails {failed:?}, not {case}"
        );
    }
}
