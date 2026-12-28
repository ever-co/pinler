// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_approvals_api::{Fingerprint, approval_outdated, needs_person};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{AssistantId, AssistantRunId, IdGenerator, WorkspaceId};
use ever_pinler_core::name::DeclName;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction};

use crate::{
    AskPlan, AskPrice, AssistantRuns, Ended, Found, MAX_RUNS_READ, Plan, PlanId, PlanShown,
    PlanStep, ReadRuns, RunPrice, RunRead, RunResult, RunState, StartRun, StartedRun, StepShown,
    StopRun, StoppedRun, assistant_not_found, assistant_paused, key_in_use, plan_not_found,
    price_unknown, run_not_found, starts_no_other, too_many_runs,
};

/// How an assistant of a test stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prepared {
    /// A person said yes to its plan, also for a start without them.
    Ready,
    /// Nobody said yes yet.
    WithoutYes,
    /// Its plan changed after the yes.
    ChangedSince,
    /// It is paused.
    Paused,
    /// Nobody knows what its model costs.
    PriceUnknown,
}

/// The plan every assistant of the suite has.
#[must_use]
pub fn plan() -> Plan {
    let look = PlanStep {
        id: "questions".to_owned(),
        uses: Some(DeclName::from_static("example.questions")),
        words: "Read what waits for an answer".to_owned(),
        at_most: Some(5),
        ..PlanStep::default()
    };
    let think = PlanStep {
        id: "product".to_owned(),
        think: true,
        words: "Say which product they mean".to_owned(),
        from: vec!["questions".to_owned()],
        ..PlanStep::default()
    };
    Plan {
        steps: vec![look, think],
        done_when: "It is clear which product they mean.".to_owned(),
    }
}

#[derive(Debug, Clone)]
struct Assistant {
    place: (WorkspaceId, ProjectId),
    prepared: Prepared,
    plan: PlanId,
    most_micros: u64,
}

#[derive(Debug, Clone)]
struct Run {
    place: (WorkspaceId, ProjectId),
    started: StartRun,
    read: RunRead,
}

#[derive(Debug, Default)]
struct Kept {
    assistants: BTreeMap<AssistantId, Assistant>,
    runs: BTreeMap<AssistantRunId, Run>,
}

/// Runs without a database, a model and a tool. Nothing works by itself: a test says with [`finish`](Self::finish) what came
/// of a run. A copy shares the same ones.
#[derive(Debug, Clone, Default)]
pub struct FakeRuns {
    ids: Arc<CountedIds>,
    kept: Arc<Mutex<Kept>>,
}

impl FakeRuns {
    /// Makes an assistant with [`plan`], and says which plan it is.
    pub fn add_assistant(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        prepared: Prepared,
        most_micros: u64,
    ) -> (AssistantId, PlanId) {
        let id = AssistantId(self.ids.next());
        let plan = PlanId(self.ids.next());
        let assistant = Assistant {
            place: (workspace, project),
            prepared,
            plan,
            most_micros,
        };
        self.kept().assistants.insert(id, assistant);
        (id, plan)
    }

    /// Ends a run with this result.
    pub fn finish(&self, run: AssistantRunId, ended: Ended, result: RunResult) {
        if let Some(run) = self.kept().runs.get_mut(&run) {
            run.read.state = ended.into();
            run.read.waits_for = None;
            run.read.result = Some(result);
        }
    }

    /// Every start that was kept, in the order they came.
    #[must_use]
    pub fn starts(&self) -> Vec<StartRun> {
        let kept = self.kept();
        kept.runs.values().map(|run| run.started.clone()).collect()
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The assistant, when it may start without a person.
    fn may_start(&self, workspace: WorkspaceId, asked: &StartRun) -> Result<(), Problem> {
        asked.check()?;
        if matches!(asked.actor, Actor::Assistant { .. }) {
            return Err(starts_no_other());
        }
        let kept = self.kept();
        let assistant = kept.assistant(workspace, asked.project, asked.assistant)?;
        match assistant.prepared {
            Prepared::Ready => Ok(()),
            Prepared::WithoutYes => Err(needs_person(&format!("/assistants/{}", asked.assistant))),
            Prepared::ChangedSince => Err(approval_outdated()),
            Prepared::Paused => Err(assistant_paused("Weekly look")),
            Prepared::PriceUnknown => Err(price_unknown("model-a")),
        }
    }
}

impl Kept {
    fn assistant(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        id: AssistantId,
    ) -> Result<&Assistant, Problem> {
        let found = self.assistants.get(&id);
        let here = found.filter(|one| one.place == (workspace, project));
        here.ok_or_else(assistant_not_found)
    }
}

impl Assistant {
    fn price(&self) -> Option<u64> {
        (self.prepared != Prepared::PriceUnknown).then_some(self.most_micros)
    }
}

#[async_trait]
impl AssistantRuns for FakeRuns {
    async fn price(&self, call: &Call, asked: AskPrice) -> Answer<Result<RunPrice, Problem>> {
        let workspace = call.scope()?.workspace();
        let kept = self.kept();
        let assistant = kept.assistant(workspace, asked.project, asked.assistant);
        Ok(assistant.map(|one| RunPrice {
            most_micros: one.price(),
        }))
    }

    async fn start(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: StartRun,
    ) -> Answer<Result<StartedRun, Problem>> {
        let workspace = call.scope()?.workspace();
        let before = {
            let kept = self.kept();
            let mut runs = kept.runs.iter();
            let same_key =
                runs.find(|(_, run)| run.place.0 == workspace && run.started.key == asked.key);
            same_key.map(|(id, run)| (*id, run.started.is_the_same(&asked)))
        };
        if let Some((run, is_the_same)) = before {
            if !is_the_same {
                return Err(key_in_use(&asked.key));
            }
            return Ok(Ok(StartedRun { run, again: true }));
        }
        if let Err(refused) = self.may_start(workspace, &asked) {
            return Ok(Err(refused));
        }
        let id = AssistantRunId(self.ids.next());
        let read = RunRead {
            run: id,
            assistant: Some(asked.assistant),
            state: RunState::Queued,
            waits_for: None,
            result: None,
            spent_micros: 0,
            cost_known: true,
        };
        let run = Run {
            place: (workspace, asked.project),
            started: asked,
            read,
        };
        self.kept().runs.insert(id, run);
        let shared = self.clone();
        FakeTransaction::on_undo(transaction, move || {
            shared.kept().runs.remove(&id);
        });
        Ok(Ok(StartedRun {
            run: id,
            again: false,
        }))
    }

    async fn read(&self, call: &Call, asked: ReadRuns) -> Answer<Vec<RunRead>> {
        let place = (call.scope()?.workspace(), asked.project);
        if asked.runs.len() > MAX_RUNS_READ {
            return Err(too_many_runs(asked.runs.len()));
        }
        let kept = self.kept();
        let runs = asked.runs.iter().filter_map(|id| kept.runs.get(id));
        let here = runs.filter(|run| run.place == place);
        Ok(here.map(|run| run.read.clone()).collect())
    }

    async fn stop(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: StopRun,
    ) -> Answer<Result<StoppedRun, Problem>> {
        let place = (call.scope()?.workspace(), asked.project);
        let mut kept = self.kept();
        let run = kept.runs.get_mut(&asked.run);
        let Some(run) = run.filter(|run| run.place == place) else {
            return Ok(Err(run_not_found()));
        };
        if run.read.state.ended().is_none() {
            let before = run.read.clone();
            run.read.state = RunState::Stopped;
            run.read.waits_for = None;
            run.read.result = Some(RunResult {
                found: Found::NotSure,
                choice: None,
                number: None,
                words_of_a_model: None,
                made: Vec::new(),
            });
            let shared = self.clone();
            FakeTransaction::on_undo(transaction, move || {
                if let Some(run) = shared.kept().runs.get_mut(&asked.run) {
                    run.read = before;
                }
            });
        }
        // Nothing of the fake is ever on its way.
        Ok(Ok(StoppedRun {
            state: run.read.state,
            on_their_way: 0,
            may_cost_micros: Some(0),
        }))
    }

    async fn plan(&self, call: &Call, asked: AskPlan) -> Answer<Result<PlanShown, Problem>> {
        let place = (call.scope()?.workspace(), asked.project);
        let kept = self.kept();
        let mut assistants = kept.assistants.iter();
        let found = assistants.find(|(_, one)| one.plan == asked.plan && one.place == place);
        let Some((id, assistant)) = found else {
            return Ok(Err(plan_not_found()));
        };
        let Plan { steps, done_when } = plan();
        let most_micros = assistant.price();
        let steps = steps.into_iter().enumerate().map(|(at, step)| StepShown {
            step,
            most_micros: most_micros.map(|most| if at == 0 { most } else { 0 }),
        });
        let mark = Fingerprint::parse("a".repeat(64)).expect("a mark");
        Ok(Ok(PlanShown {
            plan: asked.plan,
            assistant: Some(*id),
            number: 1,
            steps: steps.collect(),
            done_when,
            most_micros,
            starts: None,
            mark,
            approved: matches!(assistant.prepared, Prepared::Ready | Prepared::Paused),
        }))
    }
}
