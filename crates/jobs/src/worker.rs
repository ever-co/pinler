// SPDX-License-Identifier: Apache-2.0
//! The worker: takes jobs and turns of tasks out of their tables and runs them.

use std::collections::{BTreeMap, BTreeSet};
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::Poll;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::env::{ConfigError, DeclaredEnv, EnvVar};
use ever_pinler_core::id::JobId;
use ever_pinler_core::name::{JobKind, ModuleId, TaskName};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::DbErr;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep, timeout};
use tracing::{debug, error, warn};

use crate::clock_table::{ClockTable, Tasks, Turn};
use crate::next::{Next, Outcome, after_attempt, after_turn};
use crate::table::{Claimed, JobTable, KindRule, PutBack, Step, Wanted};
use crate::{
    IntervalTask, Job, JobDecl, JobEnd, JobError, JobHandler, PROMPT_LIMIT, RetrySchedule,
    TaskHandler, WhileOff,
};

/// The owner of the work of the platform itself. It is on for every workspace.
pub const HOST: ModuleId = ModuleId::from_static("host");

const PARALLEL: &str = "PINLER_JOBS_PARALLEL";

/// How many turns of tasks run at the same time on one server, beside the jobs.
const TASKS_AT_ONCE: usize = 4;

/// When a job of a module that is off is asked again.
const PAUSED: Duration = Duration::from_mins(1);

/// A job of a module that was off for so long is cancelled.
const CANCELLED_AFTER: time::Duration = time::Duration::days(7);

/// When a job comes back that could not even begin.
const SOON: Duration = Duration::from_secs(10);

/// How long a module has to take in that a job ended.
const TELLING: Duration = Duration::from_mins(1);

/// How long the result of a job is offered to a database that does not answer, and how often.
const SAVING: Duration = Duration::from_mins(10);
const SAVE_AGAIN: Duration = Duration::from_secs(1);

/// How long the worker stands back when the database does not answer.
const STAND_BACK: Duration = Duration::from_secs(5);

/// How long a stopping server waits for the last words about work it cut off.
const LAST_WORDS: Duration = Duration::from_secs(5);

/// The rows of jobs that ended without being done are kept for so long.
const KEPT: Duration = Duration::from_hours(24 * 90);

/// Says whether a module is on for a workspace.
#[async_trait]
pub trait Switches: Send + Sync {
    /// Whether it is on.
    async fn is_on(&self, scope: &TenantScope, module: &ModuleId) -> Result<bool, DbErr>;
}

/// How a server works on jobs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerSettings {
    /// How many jobs it runs at the same time, beside the one place for prompt kinds.
    pub parallel: usize,
    /// How often it looks for work when there was none.
    pub look_every: Duration,
    /// How long a job stays with a server that gives no sign any more. A third of it passes between two signs.
    pub hold: Duration,
    /// How long running work may go on after the server was told to stop.
    pub grace: Duration,
}

impl Default for WorkerSettings {
    fn default() -> Self {
        Self {
            parallel: 8,
            look_every: Duration::from_secs(1),
            hold: Duration::from_mins(1),
            grace: Duration::from_secs(25),
        }
    }
}

impl WorkerSettings {
    /// The variables an operator sets.
    #[must_use]
    pub fn variables() -> Vec<EnvVar> {
        let parallel = "How many background jobs one server runs at the same time.";
        vec![EnvVar::optional(PARALLEL, parallel)]
    }

    /// Reads them.
    pub fn read(env: &DeclaredEnv) -> Result<Self, ConfigError> {
        let mut settings = Self::default();
        if let Some(parallel) = env.parse::<usize>(PARALLEL)? {
            if parallel == 0 {
                return Err(ConfigError::Malformed {
                    name: PARALLEL.to_owned(),
                    reason: "it must be 1 or more".to_owned(),
                });
            }
            settings.parallel = parallel;
        }
        Ok(settings)
    }

    /// With so long from the order to stop until the worker has ended, its last words included.
    #[must_use]
    pub const fn stopping_within(mut self, time: Duration) -> Self {
        self.grace = time.saturating_sub(LAST_WORDS);
        self
    }
}

/// What a handler does with its context inside, so the worker holds the work of every module in one list.
#[async_trait]
trait Work: Send + Sync {
    async fn run(&self, job: &Job) -> Result<(), JobError>;
    async fn ended(&self, job: &Job, end: &JobEnd) -> Result<(), JobError>;
}

struct WorkOf<C> {
    cx: C,
    handler: Arc<dyn JobHandler<C>>,
}

#[async_trait]
impl<C: Send + Sync> Work for WorkOf<C> {
    async fn run(&self, job: &Job) -> Result<(), JobError> {
        self.handler.run(&self.cx, job).await
    }

    async fn ended(&self, job: &Job, end: &JobEnd) -> Result<(), JobError> {
        self.handler.ended(&self.cx, job, end).await
    }
}

struct Kind {
    rule: KindRule,
    limit: Duration,
    while_off: WhileOff,
    is_prompt: bool,
    slots: Option<Arc<Semaphore>>,
    work: Arc<dyn Work>,
}

#[async_trait]
trait TurnWork: Send + Sync {
    async fn run(&self) -> Result<(), JobError>;
}

struct TurnOf<C> {
    cx: C,
    handler: Arc<dyn TaskHandler<C>>,
}

#[async_trait]
impl<C: Send + Sync> TurnWork for TurnOf<C> {
    async fn run(&self) -> Result<(), JobError> {
        self.handler.run(&self.cx).await
    }
}

struct Task {
    every: Duration,
    limit: Duration,
    work: Arc<dyn TurnWork>,
}

/// Removes the rows of jobs nobody looks at any more.
struct Forget(JobTable);

#[async_trait]
impl TaskHandler<()> for Forget {
    async fn run(&self, (): &()) -> Result<(), JobError> {
        self.0.forget(KEPT).await?;
        Ok(())
    }
}

/// The jobs a server works on at the moment.
type Busy = Arc<Mutex<BTreeSet<JobId>>>;

/// A claimed job with its place on this server, which is free again when this is dropped.
struct Taken {
    claimed: Claimed,
    busy: Busy,
    _permit: Option<OwnedSemaphorePermit>,
}

impl Drop for Taken {
    fn drop(&mut self) {
        let busy = self.busy.lock();
        let mut busy = busy.unwrap_or_else(PoisonError::into_inner);
        busy.remove(&self.claimed.job.id);
    }
}

/// How many times as often a server looks for a prompt job while its other places are full. Somebody waits for it.
const PROMPT_LOOKS: u32 = 4;

/// The places of a server for jobs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// One for every kind.
    Any,
    /// The one that is kept for prompt kinds.
    Prompt,
}

/// What runs at the moment.
#[derive(Default)]
struct Running {
    jobs: JoinSet<()>,
    /// The job in the place for prompt kinds, or none.
    prompt: JoinSet<()>,
    tasks: JoinSet<()>,
}

/// Runs the jobs and tasks of the modules it was given. Several servers do so side by side.
pub struct Worker {
    table: JobTable,
    clock_table: ClockTable,
    switches: Arc<dyn Switches>,
    settings: WorkerSettings,
    kinds: BTreeMap<(ModuleId, JobKind), Kind>,
    tasks: BTreeMap<(ModuleId, TaskName), Task>,
    problems: Vec<String>,
    busy: Busy,
    /// Says that running work has no more time.
    cut: watch::Sender<bool>,
}

impl Worker {
    /// A worker without the work of any module.
    #[must_use]
    pub fn new(table: JobTable, switches: Arc<dyn Switches>, settings: WorkerSettings) -> Self {
        let clock_table = ClockTable::new(table.db.clone(), Arc::clone(&table.clock));
        let name = TaskName::from_static("forget-jobs");
        let forget = IntervalTask::new(name, Duration::from_hours(24), Forget(table.clone()));
        let worker = Self {
            table,
            clock_table,
            switches,
            settings,
            kinds: BTreeMap::new(),
            tasks: BTreeMap::new(),
            problems: Vec::new(),
            busy: Busy::default(),
            cut: watch::Sender::new(false),
        };
        worker.with(&HOST, &(), Vec::new(), vec![forget])
    }

    /// With the jobs and tasks of a module and the context they work in. Called twice for one module, it has both.
    #[must_use]
    pub fn with<C: Clone + Send + Sync + 'static>(
        mut self,
        module: &ModuleId,
        cx: &C,
        jobs: Vec<JobDecl<C>>,
        tasks: Vec<IntervalTask<C>>,
    ) -> Self {
        for decl in jobs {
            if decl.is_prompt && decl.limit > PROMPT_LIMIT {
                let name = &decl.kind;
                let long = format!("{module} has the prompt job {name} with more than 2 minutes");
                self.problems.push(long);
            }
            let kind = Kind {
                rule: KindRule {
                    retry: decl.retry,
                    spends_money: decl.spends_money,
                    in_a_workspace: decl.in_a_workspace,
                },
                limit: decl.limit,
                while_off: decl.while_off,
                is_prompt: decl.is_prompt,
                slots: decl.parallel.map(|most| Arc::new(Semaphore::new(most))),
                work: Arc::new(WorkOf {
                    cx: cx.clone(),
                    handler: decl.handler,
                }),
            };
            let id = (module.clone(), decl.kind.clone());
            if self.kinds.insert(id, kind).is_some() {
                let twice = format!("{module} has two kinds of job named {}", decl.kind);
                self.problems.push(twice);
            }
        }
        for decl in tasks {
            let task = Task {
                every: decl.every,
                limit: decl.limit,
                work: Arc::new(TurnOf {
                    cx: cx.clone(),
                    handler: decl.handler,
                }),
            };
            let id = (module.clone(), decl.name.clone());
            if self.tasks.insert(id, task).is_some() {
                let twice = format!("{module} has two tasks named {}", decl.name);
                self.problems.push(twice);
            }
        }
        self
    }

    /// What contradicts itself in the work it was given. A server with one of these does not start.
    #[must_use]
    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    /// Works until `stop` comes, then takes nothing new and gives what runs its time to end. What is still running after
    /// that is cut off and goes back to the other servers.
    pub async fn run(self: Arc<Self>, stop: impl Future<Output = ()> + Send) {
        let stop = pin!(stop);
        let mut stop = Stop::new(stop);
        let mut running = Running::default();
        let mut is_prepared = false;
        loop {
            let found = self.fill(&mut is_prepared, &mut running, &mut stop).await;
            if stop.came {
                break;
            }
            let pause = match found {
                Ok(()) if self.keeps_place_for_prompt(&running) => {
                    self.settings.look_every / PROMPT_LOOKS
                }
                Ok(()) => self.settings.look_every,
                Err(error) => {
                    warn!(%error, "the job queue does not answer, it is asked again");
                    STAND_BACK
                }
            };
            // Nobody stops this server while it takes work, so nothing is taken and then left lying. A stop that came wins over
            // work that ended at the same moment, or the loop would take one more job after it was told to stop.
            tokio::select! {
                biased;
                () = stop.future.as_mut() => break,
                Some(_) = running.jobs.join_next() => {}
                Some(_) = running.prompt.join_next() => {}
                Some(_) = running.tasks.join_next() => {}
                () = sleep(pause) => {}
            }
        }
        let mut finish = pin!(async {
            while running.jobs.join_next().await.is_some() {}
            while running.prompt.join_next().await.is_some() {}
            while running.tasks.join_next().await.is_some() {}
        });
        if timeout(self.settings.grace, &mut finish).await.is_err() {
            self.cut.send_replace(true);
            if timeout(LAST_WORDS, &mut finish).await.is_err() {
                warn!("the server stops while work is still running");
            }
        }
    }

    /// Runs every job that is due, one after the other, until none is.
    #[cfg(feature = "testing")]
    pub async fn run_due_jobs(&self) -> Result<usize, DbErr> {
        let ran = self.run_due_jobs_by_name().await?;
        Ok(ran.len())
    }

    /// Runs every job that is due, like [`Self::run_due_jobs`], and names each as `module/kind`.
    #[cfg(feature = "testing")]
    pub async fn run_due_jobs_by_name(&self) -> Result<Vec<String>, DbErr> {
        let mut ran = Vec::new();
        while let Some(taken) = self.take_job(Place::Any).await? {
            let claimed = &taken.claimed;
            ran.push(format!("{}/{}", claimed.module, claimed.job.kind));
            self.work_on(claimed).await;
        }
        Ok(ran)
    }

    /// Runs every task that is due once.
    #[cfg(feature = "testing")]
    pub async fn run_due_tasks(&self) -> Result<usize, DbErr> {
        let ran = self.run_due_tasks_by_name().await?;
        Ok(ran.len())
    }

    /// Runs every task that is due once, like [`Self::run_due_tasks`], and names each as `module/task`.
    #[cfg(feature = "testing")]
    pub async fn run_due_tasks_by_name(&self) -> Result<Vec<String>, DbErr> {
        let tasks = self.known_tasks();
        self.clock_table.prepare(&tasks).await?;
        let mut turns = Vec::new();
        while let Some(turn) = self.clock_table.claim(&tasks, self.settings.hold).await? {
            turns.push(turn);
        }
        let mut ran = Vec::new();
        for turn in &turns {
            let (module, task) = &turn.task;
            ran.push(format!("{module}/{task}"));
            self.take_turn(turn).await;
        }
        Ok(ran)
    }

    /// Takes as much work as there is room for, and nothing more once `stop` came: room may open while it looks (a job
    /// ends), and a stop that came before that must win over the work the room would let in.
    async fn fill<F: Future<Output = ()>>(
        self: &Arc<Self>,
        is_prepared: &mut bool,
        running: &mut Running,
        stop: &mut Stop<'_, F>,
    ) -> Result<(), DbErr> {
        let known = self.known_tasks();
        if !*is_prepared {
            self.clock_table.prepare(&known).await?;
            *is_prepared = true;
        }
        while running.tasks.len() < TASKS_AT_ONCE && !stop.has_come().await {
            let claim = self.clock_table.claim(&known, self.settings.hold);
            let Some(turn) = claim.await? else { break };
            let worker = Arc::clone(self);
            running
                .tasks
                .spawn(async move { worker.take_turn(&turn).await });
        }
        let mut is_full = running.jobs.len() >= self.settings.parallel;
        while !is_full && !stop.has_come().await {
            let Some(taken) = self.take_job(Place::Any).await? else {
                break;
            };
            let worker = Arc::clone(self);
            running
                .jobs
                .spawn(async move { worker.work_on(&taken.claimed).await });
            is_full = running.jobs.len() >= self.settings.parallel;
        }
        if is_full && running.prompt.is_empty() && !stop.has_come().await {
            let Some(taken) = self.take_job(Place::Prompt).await? else {
                return Ok(());
            };
            let worker = Arc::clone(self);
            running
                .prompt
                .spawn(async move { worker.work_on(&taken.claimed).await });
        }
        Ok(())
    }

    fn known_tasks(&self) -> Tasks {
        let tasks = self.tasks.iter();
        tasks.map(|(id, task)| (id.clone(), task.every)).collect()
    }

    /// Whether only the place for prompt kinds is free.
    fn keeps_place_for_prompt(&self, running: &Running) -> bool {
        running.jobs.len() >= self.settings.parallel
            && running.prompt.is_empty()
            && self.kinds.values().any(|kind| kind.is_prompt)
    }

    /// Takes the next job of a kind that has room on this server. Not one it works on already: after the computer slept the
    /// hold on it looks lost until the next sign, and this server would take its own job away from itself.
    async fn take_job(&self, place: Place) -> Result<Option<Taken>, DbErr> {
        let has_room = |kind: &Kind| {
            let slots = kind.slots.as_ref();
            let may_have_it = kind.is_prompt || place == Place::Any;
            may_have_it && slots.is_none_or(|slots| slots.available_permits() > 0)
        };
        let kinds = self.kinds.iter().filter(|(_, kind)| has_room(kind));
        let wanted: Wanted = kinds
            .map(|(id, kind)| (id.clone(), kind.rule.clone()))
            .collect();
        if wanted.is_empty() {
            return Ok(None);
        }
        let mine = self.busy().clone();
        let claim = self.table.claim(&wanted, &mine, self.settings.hold);
        let Some(claimed) = claim.await? else {
            return Ok(None);
        };
        self.busy().insert(claimed.job.id);
        let slots = self.kind_of(&claimed).and_then(|kind| kind.slots.clone());
        let permit = slots.and_then(|slots| slots.try_acquire_owned().ok());
        Ok(Some(Taken {
            claimed,
            busy: Arc::clone(&self.busy),
            _permit: permit,
        }))
    }

    fn busy(&self) -> MutexGuard<'_, BTreeSet<JobId>> {
        self.busy.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn kind_of(&self, claimed: &Claimed) -> Option<&Kind> {
        let id = (claimed.module.clone(), claimed.job.kind.clone());
        self.kinds.get(&id)
    }

    async fn work_on(&self, claimed: &Claimed) {
        // A claim only finds kinds of this server.
        let Some(kind) = self.kind_of(claimed) else {
            return;
        };
        match &claimed.step {
            Step::Run => self.begin(kind, claimed).await,
            Step::Tell(end) => self.tell(kind, claimed, end, claimed.told).await,
        }
    }

    /// Asks whether the module is on, then makes the attempt.
    async fn begin(&self, kind: &Kind, claimed: &Claimed) {
        match self.is_on(claimed).await {
            Ok(true) if claimed.paused_since.is_some() => {
                self.save(claimed, || self.table.resume(claimed.hold)).await;
                self.attempt(kind, claimed).await;
            }
            Ok(true) => self.attempt(kind, claimed).await,
            Ok(false) => self.pause(kind, claimed).await,
            Err(error) => {
                let back = PutBack {
                    wait: SOON,
                    gives_back: true,
                    log: Some(error.to_string()),
                    paused_since: claimed.paused_since,
                    ..PutBack::default()
                };
                self.put_back(claimed, &back).await;
            }
        }
    }

    async fn is_on(&self, claimed: &Claimed) -> Result<bool, DbErr> {
        match claimed.job.workspace {
            Some(workspace) if claimed.module != HOST => {
                let scope = TenantScope::for_workspace(workspace);
                self.switches.is_on(&scope, &claimed.module).await
            }
            _ => Ok(true),
        }
    }

    async fn pause(&self, kind: &Kind, claimed: &Claimed) {
        if kind.while_off == WhileOff::Skip {
            return self.save(claimed, || self.table.skip(claimed.hold)).await;
        }
        let now = self.table.clock.now();
        let since = claimed.paused_since.unwrap_or(now);
        if now - since >= CANCELLED_AFTER {
            return self.end(kind, claimed, &JobEnd::Cancelled).await;
        }
        let back = PutBack {
            wait: PAUSED,
            gives_back: true,
            paused_since: Some(since),
            ..PutBack::default()
        };
        self.put_back(claimed, &back).await;
    }

    async fn attempt(&self, kind: &Kind, claimed: &Claimed) {
        let (work, job) = (Arc::clone(&kind.work), claimed.job.clone());
        let is_lost = self.lose(!kind.rule.spends_money, || {
            self.table.renew(claimed.hold, self.settings.hold)
        });
        let work = async move { work.run(&job).await };
        let outcome = watch_over(work, kind.limit, self.cut_or(is_lost)).await;
        match after_attempt(&kind.rule, kind.limit, claimed.job.attempt, outcome) {
            Next::Done => self.save(claimed, || self.table.done(claimed.hold)).await,
            Next::Back(back) => self.put_back(claimed, &back).await,
            Next::End(end) => self.end(kind, claimed, &end).await,
            Next::Nothing => warn!(?claimed, "another server took the job"),
        }
    }

    async fn put_back(&self, claimed: &Claimed, back: &PutBack) {
        debug!(?claimed, ?back, "the job goes back into the queue");
        self.save(claimed, || self.table.put_back(claimed, back))
            .await;
    }

    async fn end(&self, kind: &Kind, claimed: &Claimed, end: &JobEnd) {
        warn!(?claimed, ?end, "the job ended without being done");
        self.save(claimed, || self.table.end(claimed.hold, end))
            .await;
        self.tell(kind, claimed, end, 1).await;
    }

    /// Tells the module how its job ended, then closes the row. A module that fails to take it in is told again.
    async fn tell(&self, kind: &Kind, claimed: &Claimed, end: &JobEnd, told: u32) {
        let (work, job, how) = (Arc::clone(&kind.work), claimed.job.clone(), end.clone());
        let is_lost = self.lose(true, || self.table.renew(claimed.hold, self.settings.hold));
        let work = async move { work.ended(&job, &how).await };
        // A server that cut off a paid job tells its module with its last words, so the stop does not end this.
        match watch_over(work, TELLING, is_lost).await {
            Outcome::Over(Ok(())) => self.save(claimed, || self.table.close(claimed.hold)).await,
            Outcome::Lost => {}
            outcome => {
                let Some(wait) = RetrySchedule::USUAL.wait_after(told) else {
                    error!(
                        ?claimed,
                        ?outcome,
                        "the module never took in that its job ended"
                    );
                    return self.save(claimed, || self.table.close(claimed.hold)).await;
                };
                self.save(claimed, || self.table.tell_later(claimed.hold, wait))
                    .await;
            }
        }
    }

    async fn take_turn(&self, turn: &Turn) {
        let Some(task) = self.tasks.get(&turn.task) else {
            return;
        };
        let work = Arc::clone(&task.work);
        let is_lost = self.lose(true, || self.clock_table.renew(turn, self.settings.hold));
        let work = async move { work.run().await };
        let outcome = watch_over(work, task.limit, self.cut_or(is_lost)).await;
        if outcome == Outcome::Lost {
            return;
        }
        let trouble = after_turn(task.limit, outcome);
        if let Some((log, _)) = &trouble {
            warn!(task = ?turn.task, log, "a task did not come to its end");
        }
        let save = || self.clock_table.over(turn, task.every, trouble.clone());
        offer(save).await;
    }

    /// Ends when the server has no more time, or before that with the other one.
    async fn cut_or(&self, other: impl Future<Output = Outcome> + Send) -> Outcome {
        let mut cut = self.cut.subscribe();
        tokio::select! {
            outcome = other => outcome,
            _ = cut.wait_for(|cut| *cut) => Outcome::Cut,
        }
    }

    /// Keeps the hold on a row and ends when it is lost. A database that does not answer for the length of a hold counts as
    /// lost, where somebody else may begin again.
    async fn lose<F>(&self, others_begin_again: bool, renew: impl Fn() -> F + Send) -> Outcome
    where
        F: Future<Output = Result<bool, DbErr>> + Send,
    {
        let hold = self.settings.hold;
        let mut held_until = Instant::now() + hold;
        loop {
            sleep(hold / 3).await;
            let asked = Instant::now();
            match renew().await {
                Ok(true) => held_until = asked + hold,
                Ok(false) => return Outcome::Lost,
                Err(_) if others_begin_again && Instant::now() >= held_until => {
                    return Outcome::Lost;
                }
                Err(_) => {}
            }
        }
    }

    async fn save<F>(&self, claimed: &Claimed, write: impl Fn() -> F + Send)
    where
        F: Future<Output = Result<bool, DbErr>> + Send,
    {
        if !offer(write).await {
            warn!(?claimed, "the result of the job was not saved");
        }
    }
}

impl std::fmt::Debug for Worker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (kinds, tasks) = (self.kinds.len(), self.tasks.len());
        write!(formatter, "Worker({kinds} kinds of job, {tasks} tasks)")
    }
}

/// Runs the work in a task of its own, so a panic in it ends nothing else. It ends with the work, with its time or with
/// `stops_early`, whichever comes first, and the work does not go on after that.
async fn watch_over(
    work: impl Future<Output = Result<(), JobError>> + Send + 'static,
    limit: Duration,
    stops_early: impl Future<Output = Outcome> + Send,
) -> Outcome {
    let mut running = JoinSet::new();
    running.spawn(work);
    let outcome = tokio::select! {
        biased;
        Some(over) = running.join_next() => over.map_or(Outcome::Panicked, Outcome::Over),
        () = sleep(limit) => Outcome::PastLimit,
        outcome = stops_early => outcome,
    };
    running.shutdown().await;
    outcome
}

/// Offers a result to the database until it takes it. False: the row belongs to somebody else by now, or the database did
/// not answer for too long. A late offer does no harm, because it is taken only while the hold is still the same.
async fn offer<F>(write: impl Fn() -> F + Send) -> bool
where
    F: Future<Output = Result<bool, DbErr>> + Send,
{
    let end = Instant::now() + SAVING;
    while Instant::now() < end {
        if let Ok(taken) = write().await {
            return taken;
        }
        sleep(SAVE_AGAIN).await;
    }
    false
}

/// The stop of a running server, looked at without waiting for it. Once it came it is not asked again: a finished future
/// must not be polled a second time.
struct Stop<'a, F: Future<Output = ()>> {
    future: Pin<&'a mut F>,
    came: bool,
}

impl<'a, F: Future<Output = ()>> Stop<'a, F> {
    const fn new(future: Pin<&'a mut F>) -> Self {
        Self {
            future,
            came: false,
        }
    }

    /// Whether the stop came, now: it answers at once and never waits.
    async fn has_come(&mut self) -> bool {
        if !self.came {
            let future = &mut self.future;
            self.came = poll_fn(|cx| Poll::Ready(future.as_mut().poll(cx).is_ready())).await;
        }
        self.came
    }
}
