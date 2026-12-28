// SPDX-License-Identifier: Apache-2.0
//! Work outside a request: background jobs, and tasks that run on a clock.
//!
//! The host keeps one table of jobs. A module declares its kinds with their handlers and queues a job inside the
//! transaction that made it necessary. Delivery is at least once, so a handler gives every outside call a stable key.
//! Only a kind that spends money is never begun a second time when nobody knows how the first time ended.
//!
//! Every server of an installation runs a [`Worker`] over the same table. A job belongs to the one that claimed it, for
//! as long as that one gives signs of life.
//!
//! The context `C` is what a handler works with. Modules get `ModuleContext`; this crate does not know it.

mod clock_table;
mod migrations;
mod next;
mod plan;
mod table;
mod worker;

use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{CallError, Failure};
use ever_pinler_core::id::{JobId, WorkspaceId};
use ever_pinler_core::name::{JobKind, ModuleId, TaskName};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, Txn};
use time::OffsetDateTime;
use uuid::Uuid;

pub use clock_table::make_due;
pub use migrations::queue_about_each;
pub use plan::{JobsPlan, job_runs_in};
pub use table::{JobTable, migration_set};
pub use worker::{HOST, Switches, Worker, WorkerSettings};

/// What a handler learns about its job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    /// Its id. It stays the same over all attempts, so it serves as the key of outside calls.
    pub id: JobId,
    /// Its kind.
    pub kind: JobKind,
    /// The workspace it is for. None for work of the installation.
    pub workspace: Option<WorkspaceId>,
    /// The record it is about.
    pub record: Option<Uuid>,
    /// Which attempt this is, from 1 on.
    pub attempt: u32,
    /// When it was queued.
    pub queued_at: OffsetDateTime,
}

impl Job {
    /// The scope of its workspace, or the reason to give up when a handler that needs one got none.
    pub fn scope(&self) -> Result<TenantScope, JobError> {
        let workspace = self.workspace.ok_or_else(|| {
            JobError::Permanent(format!("a job of kind {} has no workspace", self.kind))
        })?;
        Ok(TenantScope::for_workspace(workspace))
    }

    /// The record, or the reason to give up when a handler that needs one got none.
    pub fn record(&self) -> Result<Uuid, JobError> {
        self.record.ok_or_else(|| {
            JobError::Permanent(format!("a job of kind {} has no record", self.kind))
        })
    }
}

/// What a job waits for without using up an attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WaitingFor {
    /// No model can be reached.
    Model,
    /// There is no way to the internet.
    Internet,
}

/// Why an attempt did not finish the job.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum JobError {
    /// Worth another try.
    #[error("{log}")]
    Retry {
        /// What happened, for the log.
        log: String,
        /// How long to wait, when the other side said so. Otherwise the schedule of the kind decides.
        wait: Option<Duration>,
    },
    /// Not worth another try.
    #[error("{0}")]
    Permanent(String),
    /// The database failed. Worth another try, except for a kind that spends money: the money may be spent already, and
    /// what it bought could not be saved.
    #[error("{0}")]
    Database(String),
    /// Nothing is wrong with the job; something it needs is away. It runs again when that is back.
    #[error("the job waits for {0:?}")]
    Waiting(WaitingFor),
    /// Nothing is wrong with the job; its turn has not come, for example because another job holds the record. It uses
    /// up no attempt.
    #[error("not now: {why}")]
    NotNow {
        /// Why, for the log.
        why: String,
        /// How long to wait before it is asked again.
        wait: Duration,
    },
}

impl JobError {
    /// Worth another try on the usual schedule.
    #[must_use]
    pub fn retry(log: impl std::fmt::Display) -> Self {
        Self::Retry {
            log: log.to_string(),
            wait: None,
        }
    }

    /// Not now, and no attempt is used up.
    #[must_use]
    pub fn not_now(why: impl Into<String>, wait: Duration) -> Self {
        Self::NotNow {
            why: why.into(),
            wait,
        }
    }
}

impl From<CallError> for JobError {
    fn from(error: CallError) -> Self {
        let log = error.to_string();
        match error.kind {
            Failure::Retry => Self::Retry {
                log,
                wait: error.wait_seconds.map(Duration::from_secs),
            },
            Failure::Permanent | Failure::Halt => Self::Permanent(log),
        }
    }
}

impl From<DbErr> for JobError {
    fn from(error: DbErr) -> Self {
        Self::Database(error.to_string())
    }
}

/// How a job came to an end without being done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobEnd {
    /// Its last attempt failed, or one said that no other makes sense.
    Failed {
        /// What happened, for the log.
        log: String,
    },
    /// It ran past its limit, or its server stopped, and its kind spends money, so it is not started again.
    PastLimit,
    /// The module was switched off for the workspace for too long.
    Cancelled,
}

/// Does the work of one kind of job.
#[async_trait]
pub trait JobHandler<C: Sync>: Send + Sync {
    /// Makes one attempt.
    async fn run(&self, cx: &C, job: &Job) -> Result<(), JobError>;

    /// Is told once when the job ended without being done, so the module can say so on its own record.
    async fn ended(&self, cx: &C, job: &Job, end: &JobEnd) -> Result<(), JobError> {
        let _ = (cx, job, end);
        Ok(())
    }
}

const fn minutes(count: u64) -> Duration {
    Duration::from_secs(count * 60)
}

/// When a failed job is tried again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetrySchedule(pub Cow<'static, [Duration]>);

impl RetrySchedule {
    /// After 1 minute, 5 minutes, 30 minutes, 2 hours and 12 hours: six attempts.
    pub const USUAL: Self = Self(Cow::Borrowed(&[
        minutes(1),
        minutes(5),
        minutes(30),
        minutes(120),
        minutes(720),
    ]));
    /// Never.
    pub const NEVER: Self = Self(Cow::Borrowed(&[]));

    /// How long to wait after this attempt, counted from 1. None: it was the last one.
    #[must_use]
    pub fn wait_after(&self, attempt: u32) -> Option<Duration> {
        let index = usize::try_from(attempt.checked_sub(1)?).ok()?;
        self.0.get(index).copied()
    }
}

/// The longest an attempt of a prompt kind may run.
pub const PROMPT_LIMIT: Duration = minutes(2);

/// What happens to a job of a module that is off for the workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WhileOff {
    /// It waits until the module is on again. After seven days it is cancelled, and a job that queues the next one of its
    /// kind has to be queued anew then.
    Wait,
    /// It is left out for good, and its row says so.
    Skip,
}

/// A kind of job a module declares.
pub struct JobDecl<C> {
    /// Its name, unique within the module.
    pub kind: JobKind,
    /// When a failed one is tried again.
    pub retry: RetrySchedule,
    /// The longest one attempt may run. The worker keeps its hold on the job until then and renews it on its own, so a
    /// long job needs a longer limit and nothing else.
    pub limit: Duration,
    /// Whether an attempt costs money. Then the next attempt begins only when the handler itself asked for it. One that ran
    /// past its limit, lost its server, panicked or could not save its result ends the job, because nobody knows what was
    /// bought. Such a handler pays once, or saves what it got before it pays again.
    pub spends_money: bool,
    /// At most so many at the same time on one server. None: as many as the server takes.
    pub parallel: Option<usize>,
    /// At most so many at the same time for one workspace, on all servers together. See [`Self::in_a_workspace`].
    pub in_a_workspace: Option<u32>,
    /// Whether it may take the place that a server keeps for work that somebody waits for. See [`Self::prompt`].
    pub is_prompt: bool,
    /// What happens while the module is off.
    pub while_off: WhileOff,
    /// Whether the public demo runs it too. See [`Self::also_on_a_demo`].
    pub runs_on_demo: bool,
    /// Does the work.
    pub handler: Arc<dyn JobHandler<C>>,
}

impl<C: Sync> JobDecl<C> {
    /// A kind on the usual schedule, with ten minutes for an attempt.
    #[must_use]
    pub fn new(kind: JobKind, handler: impl JobHandler<C> + 'static) -> Self {
        Self {
            kind,
            retry: RetrySchedule::USUAL,
            limit: minutes(10),
            spends_money: false,
            parallel: None,
            in_a_workspace: None,
            is_prompt: false,
            while_off: WhileOff::Wait,
            runs_on_demo: false,
            handler: Arc::new(handler),
        }
    }

    /// Tried again on this schedule.
    #[must_use]
    pub fn retry(mut self, schedule: RetrySchedule) -> Self {
        self.retry = schedule;
        self
    }

    /// With so much time for an attempt.
    #[must_use]
    pub const fn limit(mut self, limit: Duration) -> Self {
        self.limit = limit;
        self
    }

    /// An attempt costs money.
    #[must_use]
    pub const fn spends_money(mut self) -> Self {
        self.spends_money = true;
        self
    }

    /// At most so many at the same time on one server.
    #[must_use]
    pub const fn parallel(mut self, most: usize) -> Self {
        self.parallel = Some(most);
        self
    }

    /// At most so many at the same time for one workspace, on all servers together, so that a workspace whose jobs take long
    /// leaves the places of the servers to the others. Servers that look at the very same moment can go one over it: this
    /// shares the places, it guards nothing.
    #[must_use]
    pub const fn in_a_workspace(mut self, most: u32) -> Self {
        self.in_a_workspace = Some(most);
        self
    }

    /// Begins at once, also when long jobs hold every place of the server: it has one place more, and only such kinds get
    /// it. An attempt has two minutes at most, so that the place is soon free again.
    #[must_use]
    pub fn prompt(mut self) -> Self {
        self.is_prompt = true;
        self.limit = self.limit.min(PROMPT_LIMIT);
        self
    }

    /// Left out while the module is off, and not made up for later.
    #[must_use]
    pub const fn skipped_while_off(mut self) -> Self {
        self.while_off = WhileOff::Skip;
        self
    }

    /// Runs on the public demo too. A demo never asks another service and never spends money, so every other kind waits
    /// there. Only for work on the rows of Pinler itself.
    #[must_use]
    pub const fn also_on_a_demo(mut self) -> Self {
        self.runs_on_demo = true;
        self
    }
}

impl<C> std::fmt::Debug for JobDecl<C> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "JobDecl({})", self.kind)
    }
}

/// Does the work of a task that runs on a clock. It must do no harm when it runs twice.
#[async_trait]
pub trait TaskHandler<C: Sync>: Send + Sync {
    /// Runs once.
    async fn run(&self, cx: &C) -> Result<(), JobError>;
}

/// A task a module runs on a clock. One server runs each turn, however many are up, and a server that slept runs it
/// once and not once for every turn it missed.
pub struct IntervalTask<C> {
    /// Its name, unique within the module.
    pub name: TaskName,
    /// How long after the start of one turn the next one is due.
    pub every: Duration,
    /// The longest one turn may run.
    pub limit: Duration,
    /// Does the work.
    pub handler: Arc<dyn TaskHandler<C>>,
}

impl<C: Sync> IntervalTask<C> {
    /// A task that runs this often.
    #[must_use]
    pub fn new(name: TaskName, every: Duration, handler: impl TaskHandler<C> + 'static) -> Self {
        Self {
            name,
            every,
            limit: minutes(10),
            handler: Arc::new(handler),
        }
    }

    /// With so much time for a turn.
    #[must_use]
    pub const fn limit(mut self, limit: Duration) -> Self {
        self.limit = limit;
        self
    }
}

impl<C> std::fmt::Debug for IntervalTask<C> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "IntervalTask({})", self.name)
    }
}

/// A job to queue. It is for the workspace of the transaction it is queued in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewJob {
    /// Its kind.
    pub kind: JobKind,
    /// The record it is about.
    pub record: Option<Uuid>,
    /// A second job of the same kind with this key is not queued while the first one is there, waiting or running. A job
    /// that has to see a change made while another one runs has the version of the record in its key. A key holds ids and
    /// states, and nothing about a person.
    pub key: Option<String>,
    /// Not before this time.
    pub run_at: Option<OffsetDateTime>,
}

impl NewJob {
    /// A job about nothing in particular, as soon as possible.
    #[must_use]
    pub const fn new(kind: JobKind) -> Self {
        Self {
            kind,
            record: None,
            key: None,
            run_at: None,
        }
    }

    /// A job about this record.
    #[must_use]
    pub const fn about(kind: JobKind, record: Uuid) -> Self {
        Self {
            kind,
            record: Some(record),
            key: None,
            run_at: None,
        }
    }

    /// Only one with this key.
    #[must_use]
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// Not before this time.
    #[must_use]
    pub const fn at(mut self, time: OffsetDateTime) -> Self {
        self.run_at = Some(time);
        self
    }
}

/// The table of jobs, as the rest of the host sees it.
#[async_trait]
pub trait JobQueue: Send + Sync {
    /// Queues a job inside the transaction, so it is there exactly when the change is. None: one with this key is
    /// there already.
    async fn add(&self, txn: &Txn, module: &ModuleId, job: NewJob) -> Result<Option<JobId>, DbErr>;

    /// Takes back the jobs of this kind about a record that have not started. The answer says how many.
    async fn withdraw(
        &self,
        txn: &Txn,
        module: &ModuleId,
        kind: &JobKind,
        record: Uuid,
    ) -> Result<u64, DbErr>;
}

/// The queue as one module sees it: only with the kinds it declares. Any other kind is refused.
#[derive(Clone)]
pub struct ModuleJobs {
    queue: Arc<dyn JobQueue>,
    module: ModuleId,
    kinds: Arc<[JobKind]>,
}

impl ModuleJobs {
    /// The queue of a module with these kinds.
    #[must_use]
    pub fn new(queue: Arc<dyn JobQueue>, module: ModuleId, kinds: Vec<JobKind>) -> Self {
        Self {
            queue,
            module,
            kinds: kinds.into(),
        }
    }

    /// Queues a job inside the transaction. None: one with this key is there already.
    pub async fn add(&self, txn: &Txn, job: NewJob) -> Result<Option<JobId>, DbErr> {
        self.declared(&job.kind)?;
        self.queue.add(txn, &self.module, job).await
    }

    /// Takes back the jobs of this kind about a record that have not started.
    pub async fn withdraw(&self, txn: &Txn, kind: &JobKind, record: Uuid) -> Result<u64, DbErr> {
        self.declared(kind)?;
        self.queue.withdraw(txn, &self.module, kind, record).await
    }

    fn declared(&self, kind: &JobKind) -> Result<(), DbErr> {
        if self.kinds.contains(kind) {
            return Ok(());
        }
        let module = &self.module;
        Err(DbErr::Custom(format!(
            "{module} declares no job of kind {kind}"
        )))
    }
}

impl std::fmt::Debug for ModuleJobs {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "ModuleJobs({})", self.module)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_schedule_makes_six_attempts() {
        let usual = RetrySchedule::USUAL;
        assert_eq!(usual.wait_after(1), Some(minutes(1)));
        assert_eq!(usual.wait_after(5), Some(minutes(720)));
        assert_eq!(usual.wait_after(6), None);
        assert_eq!(RetrySchedule::NEVER.wait_after(1), None);
    }

    #[test]
    fn the_answer_of_a_plugin_decides_about_the_next_try() {
        let busy = CallError::retry("too_many", "busy").wait(90);
        let expected = Some(Duration::from_secs(90));
        assert!(matches!(JobError::from(busy), JobError::Retry { wait, .. } if wait == expected));
        let refused = CallError::halt("no_key", "no key");
        assert!(matches!(JobError::from(refused), JobError::Permanent(_)));
    }
}
