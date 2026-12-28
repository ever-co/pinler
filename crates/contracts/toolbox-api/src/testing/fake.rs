// SPDX-License-Identifier: Apache-2.0
//! `toolbox.jobs@1` in memory, with jobs from a file.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_test_utils::{CountedIds, TEST_NOW};
use serde_json::{Map, Value};
use time::{Duration, OffsetDateTime};

use super::{MadeUpAnswer, MadeUpJob, MadeUpTool, jobs};
use crate::{
    AskPrice, BudgetOf, BudgetSpan, JobPrice, JobRun, PeopleSearch, ReadRuns, RunFailure,
    RunFinished, RunState, StartRun, ToolRunId, ToolUsed, ToolboxJobs, check_input,
    check_leave_out, job_not_found, key_in_use, no_tool, over_budget, people_search_off,
    price_unknown, without_fields,
};

const LOST: &str = "The service did not answer in time. It may have done the work, so the run was not tried again.";

const TOO_LONG: &str = "The service did not finish the work in time.";

/// A run with what the caller asked and what it holds against the budget.
#[derive(Debug, Clone)]
struct Kept {
    start: StartRun,
    run: JobRun,
    tool: MadeUpTool,
    held_usd: Option<f64>,
    /// Whether somebody it was made for was erased.
    is_erased: bool,
}

/// What belongs to one workspace.
#[derive(Debug, Clone, Default)]
struct Place {
    purpose: Option<String>,
    month_usd: Option<f64>,
    kept: Vec<Kept>,
    calls: u32,
    finished: Vec<RunFinished>,
}

#[derive(Debug, Clone)]
struct State {
    jobs: Vec<MadeUpJob>,
    places: BTreeMap<WorkspaceId, Place>,
    /// How many runs ever started, for the next id and its time.
    started: u32,
}

/// The toolbox without a catalog, a key or a service. A copy shares the same runs.
#[derive(Debug, Clone)]
pub struct FakeToolbox(Arc<Mutex<State>>);

impl Default for FakeToolbox {
    fn default() -> Self {
        Self::with(jobs())
    }
}

impl FakeToolbox {
    /// A toolbox with these jobs, for example from [`read_jobs`](super::read_jobs). People search is off, and there is no
    /// budget.
    #[must_use]
    pub fn with(jobs: Vec<MadeUpJob>) -> Self {
        Self(Arc::new(Mutex::new(State {
            jobs,
            places: BTreeMap::new(),
            started: 0,
        })))
    }

    /// An owner turns people search on with a purpose, or off.
    pub fn set_people_search(&self, workspace: WorkspaceId, purpose: Option<&str>) {
        self.state().place(workspace).purpose = purpose.map(str::to_owned);
    }

    /// The most the runs of a workspace may cost in a month, or no limit.
    pub fn set_budget(&self, workspace: WorkspaceId, month_usd: Option<f64>) {
        self.state().place(workspace).month_usd = month_usd;
    }

    /// The tool that does this job, to change it and give it back.
    #[must_use]
    pub fn tool(&self, job: &str) -> Option<MadeUpTool> {
        self.state().job(job)?.tool.clone()
    }

    /// From now on this tool does the job, or none does.
    pub fn set_tool(&self, job: &str, tool: Option<MadeUpTool>) {
        let mut state = self.state();
        let found = state.jobs.iter_mut().find(|one| one.job.id == job);
        if let Some(found) = found {
            found.tool = tool;
        }
    }

    /// Everything that is still working ends with the answer of its tool.
    pub fn finish(&self, workspace: WorkspaceId) {
        let mut state = self.state();
        let place = state.place(workspace);
        for kept in &mut place.kept {
            if kept.run.state == RunState::Working {
                place.finished.push(end(kept));
            }
        }
    }

    /// The longest time of everything that is still working is over. Nobody knows whether the work was done, so its price
    /// counts.
    pub fn run_out_of_time(&self, workspace: WorkspaceId) {
        let mut state = self.state();
        let place = state.place(workspace);
        for kept in &mut place.kept {
            if kept.run.state == RunState::Working {
                fail(&mut kept.run, "too_long", TOO_LONG, false);
                place.finished.push(ended(kept));
            }
        }
    }

    /// The time of every run that ended is over: what was asked and what came of it go.
    pub fn time_is_over(&self, workspace: WorkspaceId) {
        let mut state = self.state();
        let kept = state.place(workspace).kept.iter_mut();
        kept.filter(|kept| kept.run.state != RunState::Working)
            .for_each(erase);
    }

    /// Somebody that runs were made for is erased. A run that goes on is erased when it ends.
    pub fn erase_person(&self, workspace: WorkspaceId, person: &RecordRef) {
        let mut state = self.state();
        for kept in &mut state.place(workspace).kept {
            if kept.start.what_for == *person {
                kept.is_erased = true;
                if kept.run.state != RunState::Working {
                    erase(kept);
                }
            }
        }
    }

    /// How many calls went to a service for this workspace. Each may cost money.
    #[must_use]
    pub fn calls(&self, workspace: WorkspaceId) -> u32 {
        self.state().place(workspace).calls
    }

    /// The runs a workspace started, the oldest first, as they were asked for.
    #[must_use]
    pub fn started(&self, workspace: WorkspaceId) -> Vec<StartRun> {
        let mut state = self.state();
        let kept = state.place(workspace).kept.iter();
        kept.map(|kept| kept.start.clone()).collect()
    }

    /// The events that were sent when runs ended.
    #[must_use]
    pub fn finished(&self, workspace: WorkspaceId) -> Vec<RunFinished> {
        self.state().place(workspace).finished.clone()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    fn place(&mut self, workspace: WorkspaceId) -> &mut Place {
        self.places.entry(workspace).or_default()
    }

    fn job(&self, name: &str) -> Option<&MadeUpJob> {
        self.jobs.iter().find(|one| one.job.id == name)
    }

    /// The job and its tool, or why it cannot run in this workspace.
    fn choose(
        &self,
        workspace: WorkspaceId,
        (job, input): (&str, &Map<String, Value>),
        most_usd: Option<f64>,
    ) -> Result<(MadeUpJob, MadeUpTool), Problem> {
        let found = self.job(job).ok_or_else(job_not_found)?;
        let place = self.places.get(&workspace);
        let people_on = place.is_some_and(|place| place.purpose.is_some());
        if found.job.personal && !people_on {
            return Err(people_search_off());
        }
        let problems = found.job.input.problems(input);
        if !problems.is_empty() {
            return Err(check_input(problems));
        }
        let is_within = |tool: &&MadeUpTool| {
            most_usd.is_none_or(|most| tool.most_usd.is_some_and(|usd| usd <= most))
        };
        let tool = found.tool.as_ref().filter(is_within).ok_or_else(no_tool)?;
        Ok((found.clone(), tool.clone()))
    }
}

impl Place {
    /// Refuses what could cost more than is left. What is not over yet counts at its most.
    fn holds(&self, most_usd: Option<f64>) -> Result<(), Problem> {
        let Some(limit) = self.month_usd else {
            return Ok(());
        };
        let most = most_usd.ok_or_else(price_unknown)?;
        let of_run = |kept: &Kept| {
            let spent = kept.run.cost_usd.unwrap_or_default();
            spent + kept.held_usd.unwrap_or_default()
        };
        let spent: f64 = self.kept.iter().map(of_run).sum();
        if spent + most > limit {
            return Err(over_budget(BudgetOf::Workspace, BudgetSpan::ThisMonth));
        }
        Ok(())
    }
}

/// The row of a run that starts now.
fn begun(start: &StartRun, job: &MadeUpJob, tool: &MadeUpTool, count: u32) -> JobRun {
    let started_at = TEST_NOW + Duration::seconds(i64::from(count));
    let days = if job.job.personal { 30 } else { 90 };
    JobRun {
        id: ToolRunId(CountedIds::nth(0x700_0000 + u64::from(count))),
        key: start.key.clone(),
        project: start.project,
        job: start.job.clone(),
        what_for: start.what_for.clone(),
        state: RunState::Working,
        tool: ToolUsed {
            id: tool.id.clone(),
            service: tool.service.clone(),
            host: tool.host.clone(),
        },
        result: None,
        failure: None,
        cost_usd: None,
        personal: job.job.personal,
        started_at,
        finished_at: None,
        keep_until: started_at + Duration::days(days),
    }
}

/// Takes away what was asked and what came of it. The run, its key and its cost stay.
fn erase(kept: &mut Kept) {
    kept.start.input.clear();
    kept.run.state = RunState::Erased;
    kept.run.result = None;
    kept.run.failure = None;
}

/// Writes the answer of its tool on a run, and gives back the event.
fn end(kept: &mut Kept) -> RunFinished {
    let run = &mut kept.run;
    match &kept.tool.answer {
        MadeUpAnswer::Found { result, cost_usd } => {
            run.state = RunState::Found;
            run.result = Some(without_fields(result.clone(), &kept.start.leave_out));
            run.cost_usd = *cost_usd;
        }
        MadeUpAnswer::Nothing => run.state = RunState::Nothing,
        MadeUpAnswer::Failed { code, message } => fail(run, code, message, true),
        MadeUpAnswer::Lost => fail(run, "outcome_unknown", LOST, false),
    }
    if kept.tool.answer != MadeUpAnswer::Lost {
        kept.held_usd = None;
    }
    ended(kept)
}

/// Says when a run ended, and gives back the event.
fn ended(kept: &mut Kept) -> RunFinished {
    kept.run.finished_at = Some(ended_at(kept.run.started_at));
    if kept.is_erased {
        erase(kept);
    }
    let run = &kept.run;
    RunFinished {
        run_id: run.id,
        project_id: Some(run.project),
        job: Some(run.job.clone()),
        state: run.state,
        personal: run.personal,
    }
}

fn ended_at(started_at: OffsetDateTime) -> OffsetDateTime {
    started_at + Duration::milliseconds(400)
}

fn fail(run: &mut JobRun, code: &str, message: &str, outcome_known: bool) {
    run.state = RunState::Failed;
    run.failure = Some(RunFailure {
        code: code.to_owned(),
        message: message.to_owned(),
        outcome_known,
    });
}

#[async_trait]
impl ToolboxJobs for FakeToolbox {
    async fn price(&self, call: &Call, ask: AskPrice) -> Answer<Result<JobPrice, Problem>> {
        let workspace = call.scope()?.workspace();
        let chosen = self
            .state()
            .choose(workspace, (ask.job.as_str(), &ask.input), None);
        Ok(chosen.map(|(_, tool)| JobPrice {
            most_usd: tool.most_usd,
            waits: tool.waits,
        }))
    }

    async fn run(&self, call: &Call, start: StartRun) -> Answer<Result<JobRun, Problem>> {
        let workspace = call.scope()?.workspace();
        start.check()?;
        let mut state = self.state();
        let mut known = state.place(workspace).kept.iter();
        if let Some(kept) = known.find(|kept| kept.start.key == start.key) {
            let is_same = if kept.run.state == RunState::Erased {
                kept.start.project == start.project && kept.start.job == start.job
            } else {
                kept.start.asks_the_same(&start)
            };
            return if is_same {
                Ok(Ok(kept.run.clone()))
            } else {
                Err(key_in_use(&start.key))
            };
        }
        let asked = (start.job.as_str(), &start.input);
        let (job, tool) = match state.choose(workspace, asked, start.most_usd) {
            Ok(chosen) => chosen,
            Err(problem) => return Ok(Err(problem)),
        };
        let is_given = |name: &str| job.job.output.properties.contains(name);
        if let Some(problem) = check_leave_out(&start.leave_out, is_given) {
            return Ok(Err(problem));
        }
        if let Err(problem) = state.place(workspace).holds(tool.most_usd) {
            return Ok(Err(problem));
        }
        state.started += 1;
        let mut kept = Kept {
            run: begun(&start, &job, &tool, state.started),
            held_usd: tool.most_usd,
            start,
            tool,
            is_erased: false,
        };
        let place = state.place(workspace);
        place.calls += 1;
        if !kept.tool.waits {
            place.finished.push(end(&mut kept));
        }
        let run = kept.run.clone();
        place.kept.push(kept);
        Ok(Ok(run))
    }

    async fn read(&self, call: &Call, ask: ReadRuns) -> Answer<Vec<JobRun>> {
        let workspace = call.scope()?.workspace();
        ask.check()?;
        let mut state = self.state();
        let runs = state.place(workspace).kept.iter().map(|kept| &kept.run);
        let is_asked = |run: &&JobRun| {
            let is_named = ask.ids.contains(&run.id) || ask.keys.contains(&run.key);
            run.project == ask.project && is_named
        };
        Ok(runs.filter(is_asked).cloned().collect())
    }

    async fn people_search(&self, call: &Call, _: Nothing) -> Answer<PeopleSearch> {
        let workspace = call.scope()?.workspace();
        let purpose = self.state().place(workspace).purpose.clone();
        Ok(PeopleSearch {
            on: purpose.is_some(),
            purpose,
        })
    }
}
