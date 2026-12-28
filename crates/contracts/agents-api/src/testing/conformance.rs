// SPDX-License-Identifier: Apache-2.0

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{AssistantId, AssistantRunId, ContactId};
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, Transactions, call_in, two_workspaces};
use time::Duration;

use super::fake::{Prepared, plan};
use crate::{
    AskPlan, AskPrice, AssistantRuns, Ended, Found, MAX_RUNS_READ, PlanId, ReadRuns, RunRead,
    RunResult, RunState, StartRun, StartedRun, StopRun, StoppedRun,
};

/// What the suite needs of the thing it tests.
#[async_trait]
pub trait RunsBench: Transactions {
    /// The service.
    fn runs(&self) -> Arc<dyn AssistantRuns>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Makes a person known in a project.
    async fn add_person(&self, workspace: &Workspace, project: ProjectId) -> ContactId;

    /// Makes an assistant with [`plan`], and says which plan it is. A run costs something, and how much is known unless
    /// `prepared` says otherwise.
    async fn add_assistant(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        prepared: Prepared,
    ) -> (AssistantId, PlanId);

    /// Ends a run with this result, as if it had worked.
    async fn finish(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        run: AssistantRunId,
        ended: Ended,
        result: RunResult,
    );
}

/// A project of a workspace, and a module that starts something there.
struct Desk<'a, B> {
    bench: &'a B,
    workspace: Workspace,
    project: ProjectId,
    call: Call,
}

impl<'a, B: RunsBench> Desk<'a, B> {
    async fn at(bench: &'a B, workspace: &Workspace) -> Self {
        Self {
            bench,
            workspace: workspace.clone(),
            project: bench.add_project(workspace).await,
            call: call_in(workspace),
        }
    }

    async fn new(bench: &'a B) -> Self {
        let [acme, _] = two_workspaces();
        Self::at(bench, &acme).await
    }

    async fn assistant(&self, prepared: Prepared) -> (AssistantId, PlanId) {
        let bench = self.bench;
        bench
            .add_assistant(&self.workspace, self.project, prepared)
            .await
    }

    /// What a step of an automation asks.
    fn asks(&self, assistant: AssistantId, key: &str) -> StartRun {
        StartRun {
            project: self.project,
            assistant,
            question: "Which product do they mean?".to_owned(),
            choices: vec!["Sails".to_owned(), "Ropes".to_owned()],
            contact: None,
            until: TEST_NOW + Duration::DAY,
            key: key.to_owned(),
            cause: None,
            actor: Actor::Module(ModuleId::from_static("automation")),
        }
    }

    async fn try_start(&self, asked: StartRun) -> Answer<Result<StartedRun, Problem>> {
        let transaction = self.bench.begin(self.workspace.id).await;
        let service = self.bench.runs();
        let started = service.start(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        started
    }

    async fn start(&self, asked: StartRun) -> StartedRun {
        let started = self.try_start(asked).await;
        started.expect("an answer").expect("a run")
    }

    async fn refused(&self, asked: StartRun) -> Problem {
        let answer = self.try_start(asked).await;
        answer.expect("an answer").expect_err("a refusal")
    }

    async fn read(&self, runs: &[AssistantRunId]) -> Vec<RunRead> {
        let asked = ReadRuns {
            project: self.project,
            runs: runs.to_vec(),
        };
        let read = self.bench.runs().read(&self.call, asked).await;
        read.expect("an answer")
    }

    async fn state(&self, run: AssistantRunId) -> Option<RunState> {
        self.read(&[run]).await.first().map(|run| run.state)
    }

    async fn stop(&self, run: AssistantRunId) -> Result<StoppedRun, Problem> {
        let transaction = self.bench.begin(self.workspace.id).await;
        let asked = self.stops(run);
        let service = self.bench.runs();
        let stopped = service.stop(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        stopped.expect("an answer")
    }

    fn stops(&self, run: AssistantRunId) -> StopRun {
        StopRun {
            project: self.project,
            run,
            actor: Actor::Module(ModuleId::from_static("automation")),
        }
    }

    async fn price(&self, assistant: AssistantId) -> Result<Option<u64>, Problem> {
        let asked = AskPrice {
            project: self.project,
            assistant,
        };
        let price = self.bench.runs().price(&self.call, asked).await;
        price.expect("an answer").map(|price| price.most_micros)
    }
}

fn found(found: Found) -> RunResult {
    RunResult {
        found,
        choice: None,
        number: None,
        words_of_a_model: None,
        made: Vec::new(),
    }
}

/// What a run costs at most is known before it starts, or said to be not known.
pub async fn pricing(bench: &impl RunsBench) {
    let desk = Desk::new(bench).await;
    let (ready, _) = desk.assistant(Prepared::Ready).await;
    let price = desk.price(ready).await.expect("a price");
    assert!(price.is_some_and(|most| most > 0), "{price:?}");
    let (unknown, _) = desk.assistant(Prepared::PriceUnknown).await;
    assert_eq!(desk.price(unknown).await, Ok(None), "never 0");
    let nobody = AssistantId(CountedIds::nth(0xA55_0000));
    let missing = desk.price(nobody).await.expect_err("a refusal");
    assert_eq!(missing.code, "not_found");
}

/// One key starts one run, however often it is asked.
pub async fn starting(bench: &impl RunsBench) {
    let desk = Desk::new(bench).await;
    let (assistant, _) = desk.assistant(Prepared::Ready).await;
    let asked = || desk.asks(assistant, "step:1");
    let first = desk.start(asked()).await;
    assert!(!first.again);
    let later = StartRun {
        until: TEST_NOW + Duration::days(2),
        ..asked()
    };
    for again in [asked(), later] {
        let again = desk.start(again).await;
        let expected = StartedRun {
            run: first.run,
            again: true,
        };
        assert_eq!(again, expected);
    }
    let read = desk.read(&[first.run]).await;
    assert_eq!(read.len(), 1);
    assert_eq!(
        (read[0].run, read[0].assistant),
        (first.run, Some(assistant))
    );
    assert_eq!(read[0].state.ended(), None, "it is open");
    assert_eq!(read[0].result, None);

    let person = bench.add_person(&desk.workspace, desk.project).await;
    let (other, _) = desk.assistant(Prepared::Ready).await;
    let others = [
        StartRun {
            question: "Which day do they mean?".to_owned(),
            ..asked()
        },
        StartRun {
            choices: vec!["Sails".to_owned()],
            ..asked()
        },
        StartRun {
            contact: Some(person),
            ..asked()
        },
        StartRun {
            assistant: other,
            ..asked()
        },
    ];
    for other in others {
        let mistake = desk.try_start(other).await.expect_err("a mistake");
        assert_eq!(mistake.code, "key_in_use");
    }
    let second = desk.start(desk.asks(assistant, "step:2")).await;
    assert!(!second.again);
    assert_ne!(second.run, first.run);
}

/// Nothing stays of a call whose transaction is undone.
pub async fn undoing(bench: &impl RunsBench) {
    let desk = Desk::new(bench).await;
    let service = bench.runs();
    let (assistant, _) = desk.assistant(Prepared::Ready).await;
    let transaction = bench.begin(desk.workspace.id).await;
    let asked = desk.asks(assistant, "step:1");
    let started = service.start(&desk.call, &transaction, asked).await;
    let started = started.expect("an answer").expect("a run");
    bench.undo(transaction).await;
    assert_eq!(desk.state(started.run).await, None, "no run");
    let other = StartRun {
        question: "Which day do they mean?".to_owned(),
        ..desk.asks(assistant, "step:1")
    };
    let run = desk.start(other).await;
    assert!(!run.again, "the key is free again");

    let transaction = bench.begin(desk.workspace.id).await;
    let stops = desk.stops(run.run);
    let stopped = service.stop(&desk.call, &transaction, stops).await;
    let stopped = stopped.expect("an answer").expect("a run");
    assert_eq!(stopped.state, RunState::Stopped);
    bench.undo(transaction).await;
    let state = desk.state(run.run).await.expect("a run");
    assert_eq!(state.ended(), None, "it goes on");
}

/// Without a yes to exactly this plan, with a price nobody knows, and for another assistant nothing starts.
pub async fn refusing(bench: &impl RunsBench) {
    let desk = Desk::new(bench).await;
    let table = [
        (Prepared::WithoutYes, "needs_person"),
        (Prepared::ChangedSince, "approval_outdated"),
        (Prepared::Paused, "assistant_paused"),
        (Prepared::PriceUnknown, "price_unknown"),
    ];
    for (prepared, code) in table {
        let (assistant, _) = desk.assistant(prepared).await;
        let refused = desk.refused(desk.asks(assistant, code)).await;
        assert_eq!(refused.code, code);
        let says_where = refused.more.contains_key("approveAt");
        assert_eq!(says_where, prepared == Prepared::WithoutYes, "{code}");
    }
    let (assistant, _) = desk.assistant(Prepared::Ready).await;
    let another = StartRun {
        actor: Actor::Assistant {
            assistant: Some(assistant),
            run: AssistantRunId(CountedIds::nth(0xA55_0001)),
            works_for: None,
        },
        ..desk.asks(assistant, "step:1")
    };
    assert_eq!(desk.refused(another).await.code, "needs_person");
    let without_words = StartRun {
        question: String::new(),
        ..desk.asks(assistant, "step:1")
    };
    let refused = desk.refused(without_words).await;
    assert_eq!(refused.code, "validation_failed");
    let nobody = AssistantId(CountedIds::nth(0xA55_0000));
    let refused = desk.refused(desk.asks(nobody, "step:1")).await;
    assert_eq!(refused.code, "not_found");
    let started = desk.start(desk.asks(assistant, "step:1")).await;
    assert!(!started.again, "a refusal uses up no key");
}

/// Runs are read in the order of the question, each with what came of it.
pub async fn reading(bench: &impl RunsBench) {
    let desk = Desk::new(bench).await;
    let (assistant, _) = desk.assistant(Prepared::Ready).await;
    let first = desk.start(desk.asks(assistant, "step:1")).await.run;
    let second = desk.start(desk.asks(assistant, "step:2")).await.run;
    let result = RunResult {
        choice: Some("Sails".to_owned()),
        number: Some(2.5),
        words_of_a_model: Some("They ask about sails.".to_owned()),
        ..found(Found::Yes)
    };
    let (workspace, project) = (&desk.workspace, desk.project);
    bench
        .finish(workspace, project, first, Ended::Done, result.clone())
        .await;
    let nobody = AssistantRunId(CountedIds::nth(0xA55_0002));
    let read = desk.read(&[second, nobody, first]).await;
    let runs: Vec<AssistantRunId> = read.iter().map(|run| run.run).collect();
    assert_eq!(runs, [second, first], "one that is not there is left out");
    assert_eq!(read[1].state, RunState::Done);
    assert_eq!(read[1].result, Some(result));
    assert_eq!(read[0].result, None, "it is open");
    assert_eq!(desk.read(&[]).await, []);
    let again = desk.start(desk.asks(assistant, "step:1")).await;
    assert_eq!(
        (again.run, again.again),
        (first, true),
        "also when it is over"
    );

    let asked = ReadRuns {
        project,
        runs: vec![first; MAX_RUNS_READ + 1],
    };
    let mistake = bench.runs().read(&desk.call, asked).await;
    assert_eq!(mistake.expect_err("a mistake").code, "too_many");
}

/// A stop ends a run once, says what was on its way, and leaves one that is over as it ended.
pub async fn stopping(bench: &impl RunsBench) {
    let desk = Desk::new(bench).await;
    let (assistant, _) = desk.assistant(Prepared::Ready).await;
    let run = desk.start(desk.asks(assistant, "step:1")).await.run;
    let expected = StoppedRun {
        state: RunState::Stopped,
        on_their_way: 0,
        may_cost_micros: Some(0),
    };
    for _ in 0..2 {
        assert_eq!(desk.stop(run).await, Ok(expected));
    }
    let read = desk.read(&[run]).await;
    assert_eq!(read[0].state, RunState::Stopped);
    let result = read[0].result.as_ref().map(|result| result.found);
    assert_eq!(result, Some(Found::NotSure), "a stop is no answer");
    let again = desk.start(desk.asks(assistant, "step:1")).await;
    assert_eq!((again.run, again.again), (run, true), "it stays stopped");
    assert_eq!(desk.state(run).await, Some(RunState::Stopped));

    let over = desk.start(desk.asks(assistant, "step:2")).await.run;
    let (workspace, project) = (&desk.workspace, desk.project);
    let nothing = found(Found::No);
    bench
        .finish(workspace, project, over, Ended::NothingFound, nothing)
        .await;
    let stopped = desk.stop(over).await.expect("a run");
    assert_eq!(stopped.state, RunState::NothingFound);
    let nobody = AssistantRunId(CountedIds::nth(0xA55_0002));
    let refused = desk.stop(nobody).await.expect_err("a refusal");
    assert_eq!(refused.code, "not_found");
}

/// A plan is shown with its steps, what they cost and whether somebody said yes to it.
pub async fn showing_a_plan(bench: &impl RunsBench) {
    let desk = Desk::new(bench).await;
    let table = [
        (Prepared::Ready, true, true),
        (Prepared::WithoutYes, false, true),
        (Prepared::ChangedSince, false, true),
        (Prepared::PriceUnknown, false, false),
    ];
    for (prepared, approved, has_price) in table {
        let (assistant, id) = desk.assistant(prepared).await;
        let asked = AskPlan {
            project: desk.project,
            plan: id,
        };
        let shown = bench.runs().plan(&desk.call, asked).await;
        let shown = shown.expect("an answer").expect("a plan");
        assert_eq!((shown.plan, shown.assistant), (id, Some(assistant)));
        let steps: Vec<_> = shown.steps.iter().map(|one| one.step.clone()).collect();
        let expected = plan();
        assert_eq!(steps, expected.steps);
        assert_eq!(shown.done_when, expected.done_when);
        if prepared != Prepared::PriceUnknown {
            assert_eq!(shown.approved, approved, "{prepared:?}");
        }
        assert_eq!(shown.most_micros.is_some(), has_price, "{prepared:?}");
        let steps: Option<u64> = shown.steps.iter().map(|one| one.most_micros).sum();
        assert_eq!(steps, shown.most_micros, "the sum of its steps");
        assert_eq!(desk.price(assistant).await, Ok(shown.most_micros));
    }
    let asked = AskPlan {
        project: desk.project,
        plan: PlanId(CountedIds::nth(0xA55_0003)),
    };
    let missing = bench.runs().plan(&desk.call, asked).await;
    let missing = missing.expect("an answer").expect_err("a refusal");
    assert_eq!(missing.code, "not_found");
}

/// Another project and another workspace neither see an assistant, a plan or a run nor change it.
pub async fn keeping_apart(bench: &impl RunsBench) {
    let desk = Desk::new(bench).await;
    let (assistant, plan) = desk.assistant(Prepared::Ready).await;
    let run = desk.start(desk.asks(assistant, "step:1")).await.run;
    let [acme, birch] = two_workspaces();
    for workspace in [&acme, &birch] {
        let other = Desk::at(bench, workspace).await;
        assert_eq!(other.read(&[run]).await, []);
        let refused = other.stop(run).await.expect_err("a refusal");
        assert_eq!(refused.code, "not_found");
        let refused = other.price(assistant).await.expect_err("a refusal");
        assert_eq!(refused.code, "not_found");
        let refused = other.refused(other.asks(assistant, "step:2")).await;
        assert_eq!(refused.code, "not_found");
        let asked = AskPlan {
            project: other.project,
            plan,
        };
        let shown = bench.runs().plan(&other.call, asked).await;
        let refused = shown.expect("an answer").expect_err("a refusal");
        assert_eq!(refused.code, "not_found");
    }
    let theirs = Desk::at(bench, &birch).await;
    let (assistant, _) = theirs.assistant(Prepared::Ready).await;
    let started = theirs.start(theirs.asks(assistant, "step:1")).await;
    assert!(!started.again, "a key counts in its workspace");
    let state = desk.state(run).await.expect("a run");
    assert_eq!(state.ended(), None);
}
