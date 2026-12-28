// SPDX-License-Identifier: Apache-2.0
//! `research.runs@1` without a database: projects, runs, watches, schedules and figures come from a file.
//!
//! Writes change the fake's own copy and are undone with a transaction of the tests that is undone. A started run waits
//! for good, since the fake asks no supplier. Where the module writes a SHA-256 hex series, the fake writes zeros for a
//! started run and `pinler:` with the series key for a record.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_test_utils::{CountedIds, FakeTransaction};
use serde::Serialize;
use serde_json::{Map, Value};
use time::{Duration, OffsetDateTime};

use super::fixture::{EstimateTemplate, Fixture, Operation, Owned, StoredSchedule, StoredWatch};
use crate::{
    ANSWERS, ActionId, ActionItem, ActionStatus, Brief, Estimate, EstimateId, Figures,
    FiguresAsked, Finish, LONGEST_KEY, ListAsked, NewestAsked, PINLER, PreviousAsked, Priority,
    ProjectId, QUESTION_CONTEXT, QuestionRoutes, QuestionsAsked, RankEvidence, RecordRun, Research,
    Route, Run, RunCounts, RunFinished, RunHeader, RunId, RunStatus, ScheduleId, StartRun,
    TrackAction, TrackAsked, TrackOutcome, TrackPlan, TrackStep, Tracked, UNSUPPORTED_OPERATION,
    Watch, WatchId, check_ids, project_not_found, question_of, run_not_found,
};

/// The file of the built-in fake.
pub const SAMPLE: &str = include_str!("../../fixtures/research.json");

/// The sentence of a request key another request used.
const KEY_TAKEN: &str = "This idempotency key belongs to another request.";

/// The longest name of a watch made for a question.
const LONGEST_WATCH_NAME: usize = 160;

#[derive(Debug, Clone)]
struct State {
    fixture: Fixture,
    keys: BTreeMap<(ProjectId, String), RunId>,
    finished: Vec<RunFinished>,
    estimates: Vec<Estimate>,
    asked: Vec<String>,
    made: u64,
}

impl State {
    fn new_id(&mut self) -> uuid::Uuid {
        self.made += 1;
        CountedIds::nth(0xF000 + self.made)
    }

    fn owns(&self, workspace: WorkspaceId, project: ProjectId) -> bool {
        let projects = self.fixture.projects.iter();
        projects
            .filter(|one| one.workspace == workspace)
            .any(|one| one.id == project)
    }

    fn runs_of(&self, project: ProjectId) -> impl Iterator<Item = &Run> {
        let runs = self.fixture.runs.iter();
        runs.filter(move |run| run.project == project)
    }

    /// The watches of a project that ask buyer questions on answer routes, the oldest first.
    fn question_watches(&self, project: ProjectId) -> Vec<StoredWatch> {
        let watches = self.fixture.watches.iter();
        let own = watches.filter(|one| one.project == project);
        let asking = own.filter(|one| one.kind == "prompt" && one.capability == ANSWERS);
        let mut asking: Vec<StoredWatch> = asking.cloned().collect();
        asking.sort_by_key(|one| (one.created_at, one.id));
        asking
    }

    /// The schedules that ask exactly what the watch asks, the oldest first.
    fn schedules_of(&self, watch: &StoredWatch) -> Vec<StoredSchedule> {
        let schedules = self.fixture.schedules.iter();
        let own = schedules.filter(|one| one.project == watch.project);
        let same = own.filter(|one| {
            let route = one.provider == watch.provider && one.capability == ANSWERS;
            route && one.input == watch.input
        });
        let mut same: Vec<StoredSchedule> = same.cloned().collect();
        same.sort_by_key(|one| (one.created_at, one.id));
        same
    }

    fn step(&self, project: ProjectId, provider: &str, request: &Map<String, Value>) -> Planned {
        let key = route_key(request);
        let watches = self.question_watches(project).into_iter();
        let on_route = watches.filter(|one| one.provider == provider);
        let asking = on_route.filter(|one| route_key(&one.input) == key);
        let routed: Vec<(StoredWatch, Vec<StoredSchedule>)> = asking
            .map(|watch| {
                let planned = self.schedules_of(&watch);
                (watch, planned)
            })
            .collect();
        let mut scheduled = routed.iter().filter(|(_, planned)| !planned.is_empty());
        let current = scheduled.clone().find(|(watch, _)| watch.input == *request);
        let chosen = match (current, scheduled.next(), routed.first()) {
            (Some(current), _, _) => (TrackAction::Keep, Some(current.clone())),
            (None, Some(outdated), _) => (TrackAction::Update, Some(outdated.clone())),
            (None, None, Some(unscheduled)) => (TrackAction::Schedule, Some(unscheduled.clone())),
            (None, None, None) => (TrackAction::Create, None),
        };
        Planned {
            action: chosen.0,
            request: request.clone(),
            routed: chosen.1,
        }
    }

    fn add_schedule(
        &mut self,
        project: ProjectId,
        asked: &TrackAsked,
        input: &Map<String, Value>,
    ) -> ScheduleId {
        let id = ScheduleId(self.new_id());
        let schedule = StoredSchedule {
            id,
            project,
            provider: asked.provider.clone(),
            capability: ANSWERS.to_owned(),
            input: input.clone(),
            interval_minutes: asked.interval_minutes,
            next_run_at: self.fixture.now + Duration::minutes(i64::from(asked.interval_minutes)),
            enabled: true,
            created_at: self.fixture.now,
        };
        self.fixture.schedules.push(schedule);
        id
    }

    fn set_watch_input(&mut self, watch: WatchId, input: &Map<String, Value>) {
        let found = self.fixture.watches.iter_mut().find(|one| one.id == watch);
        if let Some(found) = found {
            found.input.clone_from(input);
        }
    }

    fn apply(&mut self, project: ProjectId, asked: &TrackAsked, step: Planned) -> Option<Tracked> {
        let question = question_of(&step.request).unwrap_or_default().to_owned();
        let tracked = |watch, schedule| Tracked {
            question: question.clone(),
            watch,
            schedule,
        };
        match (step.action, step.routed) {
            (TrackAction::Keep, _) => None,
            (TrackAction::Update, Some((watch, planned))) => {
                self.set_watch_input(watch.id, &step.request);
                let ids: BTreeSet<ScheduleId> = planned.iter().map(|one| one.id).collect();
                let schedules = self.fixture.schedules.iter_mut();
                for schedule in schedules.filter(|one| ids.contains(&one.id)) {
                    schedule.input.clone_from(&step.request);
                }
                let first = planned.first().map(|one| one.id)?;
                Some(tracked(watch.id, first))
            }
            (TrackAction::Schedule, Some((watch, _))) => {
                self.set_watch_input(watch.id, &step.request);
                let schedule = self.add_schedule(project, asked, &step.request);
                Some(tracked(watch.id, schedule))
            }
            _ => {
                let watch = WatchId(self.new_id());
                let name: String = question.chars().take(LONGEST_WATCH_NAME).collect();
                self.fixture.watches.push(StoredWatch {
                    id: watch,
                    project,
                    name,
                    kind: "prompt".to_owned(),
                    provider: asked.provider.clone(),
                    capability: ANSWERS.to_owned(),
                    input: step.request.clone(),
                    created_at: self.fixture.now,
                });
                let schedule = self.add_schedule(project, asked, &step.request);
                Some(tracked(watch, schedule))
            }
        }
    }
}

/// The step of one request, with the watch it found and that watch's schedules.
struct Planned {
    action: TrackAction,
    request: Map<String, Value>,
    routed: Option<(StoredWatch, Vec<StoredSchedule>)>,
}

/// A request without the fields that follow the product profile and the saved competitors.
fn route_key(request: &Map<String, Value>) -> Map<String, Value> {
    let mut key = request.clone();
    for field in QUESTION_CONTEXT {
        key.remove(field);
    }
    key
}

fn header(run: &Run) -> RunHeader {
    RunHeader {
        id: run.id,
        project: run.project,
        provider: run.provider.clone(),
        capability: run.capability.clone(),
        schedule: run.schedule,
        status: run.status,
        series: run.series.clone(),
        created_at: run.created_at,
        completed_at: run.completed_at,
    }
}

fn newest_first<T>(items: &mut [T], key: impl Fn(&T) -> (OffsetDateTime, uuid::Uuid)) {
    items.sort_by_key(|one| std::cmp::Reverse(key(one)));
}

/// The service of `research.runs@1` read from a file. A copy shares the same state.
#[derive(Debug, Clone)]
pub struct FakeResearch(Arc<Mutex<State>>);

impl FakeResearch {
    /// The fake a file describes.
    ///
    /// # Errors
    ///
    /// When the file is no description of research.
    pub fn from_file(text: &str) -> Result<Self, String> {
        let fixture: Fixture = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let state = State {
            fixture,
            keys: BTreeMap::new(),
            finished: Vec::new(),
            estimates: Vec::new(),
            asked: Vec::new(),
            made: 0,
        };
        Ok(Self(Arc::new(Mutex::new(state))))
    }

    /// The built-in fake.
    #[must_use]
    pub fn sample() -> Self {
        Self::from_file(SAMPLE).expect("the file of this crate")
    }

    /// Moves its clock, which dates what it makes from now on.
    pub fn set_now(&self, now: OffsetDateTime) {
        self.state().fixture.now = now;
    }

    /// Adds a watch that asks these values of an answer route without a schedule, as a person makes one by hand.
    pub fn add_watch(
        &self,
        project: ProjectId,
        provider: &str,
        input: Map<String, Value>,
    ) -> WatchId {
        let mut state = self.state();
        let id = WatchId(state.new_id());
        let watch = StoredWatch {
            id,
            project,
            name: question_of(&input).unwrap_or_default().to_owned(),
            kind: "prompt".to_owned(),
            provider: provider.to_owned(),
            capability: ANSWERS.to_owned(),
            input,
            created_at: state.fixture.now,
        };
        state.fixture.watches.push(watch);
        id
    }

    /// What was asked, one line each: the operation and its input in JSON.
    #[must_use]
    pub fn asked(&self) -> Vec<String> {
        self.state().asked.clone()
    }

    /// The events of finished runs it sent and kept, the oldest first.
    #[must_use]
    pub fn finished(&self) -> Vec<RunFinished> {
        self.state().finished.clone()
    }

    /// The estimates it stored, the oldest first.
    #[must_use]
    pub fn estimates(&self) -> Vec<Estimate> {
        self.state().estimates.clone()
    }

    /// A run as it is now, of any project.
    #[must_use]
    pub fn run(&self, id: RunId) -> Option<Run> {
        let state = self.state();
        state.fixture.runs.iter().find(|run| run.id == id).cloned()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes the question and says whether the project is of the workspace of the call.
    fn begin(
        &self,
        call: &Call,
        operation: &str,
        input: &impl Serialize,
        project: ProjectId,
    ) -> Answer<Result<MutexGuard<'_, State>, Problem>> {
        let workspace = call.scope()?.workspace();
        let mut state = self.state();
        let json = serde_json::to_string(input).unwrap_or_default();
        state.asked.push(format!("{operation} {json}"));
        if !state.owns(workspace, project) {
            return Ok(Err(project_not_found()));
        }
        Ok(Ok(state))
    }

    /// Undoes the changes of the call when the caller's transaction is undone.
    fn on_undo(&self, transaction: &dyn Transaction, before: Fixture) {
        let shared = Arc::clone(&self.0);
        FakeTransaction::on_undo(transaction, move || {
            let mut state = shared.lock().unwrap_or_else(PoisonError::into_inner);
            state.fixture = before;
        });
    }
}

macro_rules! own_project {
    ($self:ident, $call:ident, $operation:literal, $input:expr, $project:expr) => {
        match $self.begin($call, $operation, $input, $project)? {
            Ok(state) => state,
            Err(problem) => return Ok(Err(problem)),
        }
    };
}

#[async_trait]
impl Research for FakeResearch {
    async fn start(&self, call: &Call, start: StartRun) -> Answer<Result<Run, Problem>> {
        let length = start.key.as_ref().map(|key| key.chars().count());
        if length.is_some_and(|length| !(1..=LONGEST_KEY).contains(&length)) {
            let log = "a request key of no or too many characters";
            return Err(CallError::permanent("invalid_key", log));
        }
        let mut state = own_project!(self, call, "start", &start, start.project);
        if let Some(key) = &start.key {
            let repeated = state.keys.get(&(start.project, key.clone())).copied();
            let current =
                repeated.and_then(|id| state.fixture.runs.iter().find(|run| run.id == id));
            if let Some(current) = current {
                let same = current.provider == start.provider
                    && current.capability == start.capability
                    && current.input == start.input;
                return Ok(if same {
                    Ok(current.clone())
                } else {
                    Err(Problem::conflict("request_key_taken", KEY_TAKEN))
                });
            }
        }
        let operation = Operation {
            provider: start.provider.clone(),
            capability: start.capability.clone(),
        };
        if !state.fixture.operations.contains(&operation) {
            return Ok(Err(Problem::bad_request(UNSUPPORTED_OPERATION)));
        }
        let run = Run {
            id: RunId(state.new_id()),
            project: start.project,
            provider: start.provider,
            capability: start.capability,
            input: start.input,
            series: "0".repeat(64),
            status: RunStatus::Queued,
            schedule: None,
            error: None,
            observations: Vec::new(),
            recommendations: Vec::new(),
            cost: None,
            created_at: state.fixture.now,
            started_at: None,
            completed_at: None,
        };
        if let Some(key) = start.key {
            state.keys.insert((run.project, key), run.id);
        }
        state.fixture.runs.push(run.clone());
        Ok(Ok(run))
    }

    async fn record(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        record: RecordRun,
    ) -> Answer<Result<Nothing, Problem>> {
        record.check()?;
        let mut state = own_project!(self, call, "record", &record, record.project);
        let known = state.fixture.runs.iter().any(|run| run.id == record.id);
        if known {
            return Ok(Ok(Nothing {}));
        }
        let before = state.fixture.clone();
        for (position, one) in record.recommendations.iter().enumerate() {
            let item = ActionItem {
                id: ActionId::from(state.new_id()),
                run: record.id,
                position: u32::try_from(position).unwrap_or(u32::MAX),
                title: one.title.clone(),
                reason: one.reason.clone(),
                priority: one.priority.unwrap_or(Priority::Medium),
                status: ActionStatus::Open,
                created_at: record.at,
            };
            let project = record.project;
            state.fixture.actions.push(Owned { project, item });
        }
        let run = Run {
            id: record.id,
            project: record.project,
            provider: PINLER.to_owned(),
            capability: record.capability.clone(),
            input: record.input,
            series: format!("pinler:{}", record.series_key),
            status: RunStatus::Completed,
            schedule: None,
            error: None,
            observations: record.observations,
            recommendations: record.recommendations,
            cost: None,
            created_at: record.at,
            started_at: Some(record.at),
            completed_at: Some(record.at),
        };
        state.fixture.runs.push(run);
        state.finished.push(RunFinished {
            run_id: record.id,
            project_id: record.project,
            status: Finish::Completed,
            capability: record.capability,
            completed_at: record.at,
            trigger: record.trigger,
        });
        drop(state);
        self.on_undo(transaction, before);
        let shared = Arc::clone(&self.0);
        FakeTransaction::on_undo(transaction, move || {
            let mut state = shared.lock().unwrap_or_else(PoisonError::into_inner);
            state.finished.retain(|event| event.run_id != record.id);
        });
        Ok(Ok(Nothing {}))
    }

    async fn runs(&self, call: &Call, ids: Vec<RunId>) -> Answer<Vec<RunHeader>> {
        check_ids(&ids)?;
        let workspace = call.scope()?.workspace();
        let mut state = self.state();
        let json = serde_json::to_string(&ids).unwrap_or_default();
        state.asked.push(format!("runs {json}"));
        let mut seen = BTreeSet::new();
        let each_once = ids.into_iter().filter(|id| seen.insert(*id));
        let found = each_once.filter_map(|id| {
            let run = state.fixture.runs.iter().find(|run| run.id == id)?;
            state.owns(workspace, run.project).then(|| header(run))
        });
        Ok(found.collect())
    }

    async fn rank_evidence(
        &self,
        call: &Call,
        run: RunId,
    ) -> Answer<Result<RankEvidence, Problem>> {
        let workspace = call.scope()?.workspace();
        let mut state = self.state();
        state.asked.push(format!("rank-evidence \"{run}\""));
        let found = state.fixture.runs.iter().find(|one| one.id == run);
        let found = found.filter(|one| state.owns(workspace, one.project));
        let Some(found) = found else {
            return Ok(Err(run_not_found()));
        };
        Ok(Ok(RankEvidence::of(run, &found.observations)))
    }

    async fn previous_completed(
        &self,
        call: &Call,
        asked: PreviousAsked,
    ) -> Answer<Result<Option<RunHeader>, Problem>> {
        let state = own_project!(self, call, "previous-completed", &asked, asked.project);
        let same = state
            .runs_of(asked.project)
            .filter(|run| run.series == asked.series);
        let completed = same.filter(|run| run.status == RunStatus::Completed);
        let before = completed.filter(|run| run.completed_at.is_some_and(|at| at < asked.before));
        let newest = before.max_by_key(|run| (run.completed_at, run.id));
        Ok(Ok(newest.map(header)))
    }

    async fn newest(
        &self,
        call: &Call,
        asked: NewestAsked,
    ) -> Answer<Result<Option<Run>, Problem>> {
        let state = own_project!(self, call, "newest", &asked, asked.project);
        let of_capability = state
            .runs_of(asked.project)
            .filter(|run| run.capability == asked.capability);
        let completed = of_capability.filter(|run| run.status == RunStatus::Completed);
        let newest = completed.max_by_key(|run| (run.completed_at, run.id));
        Ok(Ok(newest.cloned()))
    }

    async fn question_routes(
        &self,
        call: &Call,
        asked: QuestionsAsked,
    ) -> Answer<Result<Vec<QuestionRoutes>, Problem>> {
        asked.check()?;
        let state = own_project!(self, call, "question-routes", &asked, asked.project);
        let watches = state.question_watches(asked.project);
        let mut seen = BTreeSet::new();
        let each_once = asked.questions.iter().filter(|one| seen.insert(*one));
        let answer = each_once.map(|question| {
            let asking = watches
                .iter()
                .filter(|watch| question_of(&watch.input) == Some(question.as_str()));
            let routes = asking.map(|watch| {
                let schedules = state.schedules_of(watch);
                let first = schedules.first();
                let text = |name: &str| {
                    watch
                        .input
                        .get(name)
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                };
                Route {
                    watch: watch.id,
                    provider: watch.provider.clone(),
                    engine: text("engine"),
                    model: text("model"),
                    schedule: first.map(|one| one.id),
                    interval_minutes: first.map(|one| one.interval_minutes),
                    enabled: first.map(|one| one.enabled),
                    next_run_at: first.map(|one| one.next_run_at),
                }
            });
            QuestionRoutes {
                question: question.clone(),
                routes: routes.collect(),
            }
        });
        Ok(Ok(answer.collect()))
    }

    async fn pause(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: QuestionsAsked,
    ) -> Answer<Result<u64, Problem>> {
        asked.check()?;
        let mut state = own_project!(self, call, "pause", &asked, asked.project);
        let before = state.fixture.clone();
        let watches = state.question_watches(asked.project).into_iter();
        let removed = watches.filter(|watch| {
            let question = question_of(&watch.input).unwrap_or_default();
            asked.questions.iter().any(|one| one == question)
        });
        let planned: Vec<StoredSchedule> = removed
            .flat_map(|watch| state.schedules_of(&watch))
            .collect();
        let running: BTreeSet<ScheduleId> = planned
            .iter()
            .filter(|one| one.enabled)
            .map(|one| one.id)
            .collect();
        let schedules = state.fixture.schedules.iter_mut();
        for schedule in schedules.filter(|one| running.contains(&one.id)) {
            schedule.enabled = false;
        }
        drop(state);
        self.on_undo(transaction, before);
        Ok(Ok(u64::try_from(running.len()).unwrap_or(u64::MAX)))
    }

    async fn plan(&self, call: &Call, asked: TrackAsked) -> Answer<Result<TrackPlan, Problem>> {
        asked.check()?;
        let mut state = own_project!(self, call, "plan", &asked, asked.project);
        let template: Option<EstimateTemplate> =
            state.fixture.estimates.get(&asked.provider).cloned();
        let Some(template) = template else {
            return Ok(Err(Problem::bad_request(UNSUPPORTED_OPERATION)));
        };
        let requests = asked.requests.iter();
        let planned = requests.map(|request| state.step(asked.project, &asked.provider, request));
        let steps = planned.map(|one| {
            let routed = one.routed.as_ref();
            TrackStep {
                action: one.action,
                question: question_of(&one.request).unwrap_or_default().to_owned(),
                watch: routed.map(|(watch, _)| watch.id),
                schedules: routed.map_or_else(Vec::new, |(_, planned)| {
                    planned.iter().map(|schedule| schedule.id).collect()
                }),
            }
        });
        let steps: Vec<TrackStep> = steps.collect();
        let estimate = Estimate {
            id: EstimateId(state.new_id()),
            provider: asked.provider.clone(),
            capability: ANSWERS.to_owned(),
            series: template.series,
            metered_runs: template.metered_runs,
            planned_calls: template.planned_calls,
            cost: template.cost,
            created_at: state.fixture.now,
        };
        state.estimates.push(estimate.clone());
        Ok(Ok(TrackPlan { steps, estimate }))
    }

    async fn track(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: TrackAsked,
    ) -> Answer<Result<TrackOutcome, Problem>> {
        asked.check()?;
        let mut state = own_project!(self, call, "track", &asked, asked.project);
        let before = state.fixture.clone();
        let mut outcome = TrackOutcome::default();
        for request in &asked.requests {
            let step = state.step(asked.project, &asked.provider, request);
            let action = step.action;
            let Some(done) = state.apply(asked.project, &asked, step) else {
                continue;
            };
            match action {
                TrackAction::Update => outcome.updated.push(done),
                _ => outcome.tracked.push(done),
            }
        }
        drop(state);
        self.on_undo(transaction, before);
        Ok(Ok(outcome))
    }

    async fn figures(&self, call: &Call, asked: FiguresAsked) -> Answer<Result<Figures, Problem>> {
        asked.check()?;
        let state = own_project!(self, call, "figures", &asked, asked.project);
        let held = state.fixture.figures.get(&asked.project).cloned();
        let empty = || Figures {
            days: asked.days,
            run_counts: RunCounts::default(),
            answer_coverage: Vec::new(),
            organic_ranks: Vec::new(),
        };
        let mut figures = held.unwrap_or_else(empty);
        figures.days = asked.days;
        Ok(Ok(figures))
    }

    async fn recent_runs(
        &self,
        call: &Call,
        asked: ListAsked,
    ) -> Answer<Result<Vec<Run>, Problem>> {
        let limit = asked.checked_limit()?;
        let state = own_project!(self, call, "recent-runs", &asked, asked.project);
        let mut runs: Vec<Run> = state.runs_of(asked.project).cloned().collect();
        newest_first(&mut runs, |run| (run.created_at, run.id.uuid()));
        runs.truncate(limit);
        Ok(Ok(runs))
    }

    async fn actions(
        &self,
        call: &Call,
        asked: ListAsked,
    ) -> Answer<Result<Vec<ActionItem>, Problem>> {
        let limit = asked.checked_limit()?;
        let state = own_project!(self, call, "actions", &asked, asked.project);
        let own = state
            .fixture
            .actions
            .iter()
            .filter(|one| one.project == asked.project);
        let mut actions: Vec<ActionItem> = own.map(|one| one.item.clone()).collect();
        newest_first(&mut actions, |action| (action.created_at, action.id.uuid()));
        actions.truncate(limit);
        Ok(Ok(actions))
    }

    async fn watchlist(
        &self,
        call: &Call,
        asked: ListAsked,
    ) -> Answer<Result<Vec<Watch>, Problem>> {
        let limit = asked.checked_limit()?;
        let state = own_project!(self, call, "watchlist", &asked, asked.project);
        let own = state
            .fixture
            .watches
            .iter()
            .filter(|one| one.project == asked.project);
        let mut watches: Vec<Watch> = own.map(StoredWatch::view).collect();
        newest_first(&mut watches, |watch| (watch.created_at, watch.id.uuid()));
        watches.truncate(limit);
        Ok(Ok(watches))
    }

    async fn briefs(&self, call: &Call, asked: ListAsked) -> Answer<Result<Vec<Brief>, Problem>> {
        let limit = asked.checked_limit()?;
        let state = own_project!(self, call, "briefs", &asked, asked.project);
        let own = state
            .fixture
            .briefs
            .iter()
            .filter(|one| one.project == asked.project);
        let mut briefs: Vec<Brief> = own.map(|one| one.item.clone()).collect();
        newest_first(&mut briefs, |brief| (brief.created_at, brief.id.uuid()));
        briefs.truncate(limit);
        Ok(Ok(briefs))
    }
}
