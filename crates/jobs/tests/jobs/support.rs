// SPDX-License-Identifier: Apache-2.0
//! A database, a clock that stands still, and handlers that do as they are told.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::{Clock, FixedClock};
use ever_pinler_core::id::{IdGenerator, JobId, SystemIds};
use ever_pinler_core::name::{JobKind, ModuleId};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_db::{Db, DbErr, workspaces};
use ever_pinler_jobs::{
    Job, JobDecl, JobEnd, JobError, JobHandler, JobQueue, JobTable, NewJob, Switches, Worker,
    WorkerSettings, migration_set,
};
use ever_pinler_test_utils::{TEST_NOW, test_clock, two_workspaces};
use sea_orm::QueryOrder;
use sea_orm::entity::prelude::*;
use time::OffsetDateTime;
use tokio::sync::{Notify, oneshot};
use tokio::task::JoinHandle;

pub const PINS: ModuleId = ModuleId::from_static("pins");
pub const PUBLISH: JobKind = JobKind::from_static("publish");

/// The table as an operator sees it.
pub mod row {
    use sea_orm::entity::prelude::*;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "host_jobs")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: Uuid,
        pub state: String,
        pub available_at: TimeDateTimeWithTimeZone,
        pub attempt: i32,
        pub told: i32,
        pub waits_for: Option<String>,
        pub ending: Option<String>,
        pub log: Option<String>,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// Which modules are off, for every workspace.
#[derive(Default)]
pub struct Off(Mutex<BTreeSet<ModuleId>>);

impl Off {
    pub fn switch(&self, module: &ModuleId, is_on: bool) {
        let mut off = self.0.lock().expect("the list");
        if is_on {
            off.remove(module);
        } else {
            off.insert(module.clone());
        }
    }
}

#[async_trait]
impl Switches for Off {
    async fn is_on(&self, _: &TenantScope, module: &ModuleId) -> Result<bool, DbErr> {
        Ok(!self.0.lock().expect("the list").contains(module))
    }
}

pub struct Bench {
    pub database: TestDatabase,
    pub clock: Arc<FixedClock>,
    pub off: Arc<Off>,
    pub db: Db,
}

impl Bench {
    pub async fn new() -> Self {
        let database = TestDatabase::migrated([migration_set()]).await;
        let db = database.app().await;
        let txn = database.owner().await.txn().await.expect("a transaction");
        for workspace in two_workspaces() {
            let added = workspaces::add(&txn, &workspace, TEST_NOW).await;
            added.expect("a workspace");
        }
        txn.commit().await.expect("the workspaces are there");
        Self {
            database,
            clock: Arc::new(test_clock()),
            off: Arc::default(),
            db,
        }
    }

    pub fn now(&self) -> OffsetDateTime {
        self.clock.now()
    }

    /// The table as a server of its own sees it.
    pub async fn table(&self) -> JobTable {
        let ids: Arc<dyn IdGenerator> = Arc::new(SystemIds);
        let clock = Arc::clone(&self.clock);
        JobTable::new(self.database.app().await, clock, ids)
    }

    /// A server without the work of any module.
    pub async fn bare(&self, settings: WorkerSettings) -> Worker {
        let off = Arc::clone(&self.off);
        Worker::new(self.table().await, off, settings)
    }

    /// A server that knows these kinds of the module `pins`.
    pub async fn server(&self, jobs: Vec<JobDecl<()>>) -> Arc<Worker> {
        let bare = self.bare(quick()).await;
        Arc::new(bare.with(&PINS, &(), jobs, Vec::new()))
    }

    /// Queues a job for the first workspace.
    pub async fn add(&self, job: NewJob) -> Option<JobId> {
        self.add_for(0, job).await
    }

    /// Queues a job for one of the two workspaces.
    pub async fn add_for(&self, workspace: usize, job: NewJob) -> Option<JobId> {
        let scope = TenantScope::for_workspace(two_workspaces()[workspace].id);
        let txn = self.db.tenant_txn(&scope).await.expect("a transaction");
        let added = self.table().await.add(&txn, &PINS, job).await;
        txn.commit().await.expect("the job is there");
        added.expect("the table answers")
    }

    pub async fn rows(&self) -> Vec<row::Model> {
        let txn = self.db.plain_txn().await.expect("a transaction");
        let rows = row::Entity::find().order_by_asc(row::Column::Id);
        rows.all(txn.conn()).await.expect("the rows")
    }

    /// The only row there is.
    pub async fn only_row(&self) -> row::Model {
        let mut rows = self.rows().await;
        assert_eq!(rows.len(), 1, "{rows:?}");
        rows.remove(0)
    }
}

/// Gives up its work soon after it was told to stop.
pub fn quick() -> WorkerSettings {
    WorkerSettings {
        look_every: Duration::from_millis(20),
        grace: Duration::from_millis(200),
        ..WorkerSettings::default()
    }
}

/// Lets a server work until the sender is used.
pub fn start(server: Arc<Worker>) -> (oneshot::Sender<()>, JoinHandle<()>) {
    let (stop, stopped) = oneshot::channel();
    let running = tokio::spawn(server.run(async {
        stopped.await.expect("somebody stops it");
    }));
    (stop, running)
}

/// What a handler does.
#[derive(Debug, Clone)]
pub enum Act {
    /// Calls the other side and is done.
    Work,
    /// Stops for good before it calls.
    HangBeforeTheCall,
    /// Calls, then stops for good.
    HangAfterTheCall,
    /// Calls, then waits until the test lets it go on.
    WaitAfterTheCall,
    /// Calls, then fails so.
    Fail(JobError),
    /// Calls, then panics.
    Panic,
}

/// What a handler went through, shared by the copies of it on several servers.
#[derive(Default)]
pub struct Diary {
    /// The calls to the other side, as the records they were for.
    pub calls: Mutex<Vec<Option<Uuid>>>,
    attempts: Mutex<Vec<u32>>,
    ends: Mutex<Vec<JobEnd>>,
    /// Its module fails to take the end in this often.
    pub deaf: Mutex<u32>,
    /// A handler is as far as it goes.
    pub reached: Notify,
    /// Lets a waiting handler go on.
    pub go_on: Notify,
    pub was_dropped: AtomicBool,
}

impl Diary {
    /// How many calls the other side saw.
    pub fn count(&self) -> usize {
        self.calls.lock().expect("the calls").len()
    }

    /// The numbers of the attempts that began.
    pub fn attempts(&self) -> Vec<u32> {
        self.attempts.lock().expect("the attempts").clone()
    }

    /// The ends its module was told.
    pub fn ends(&self) -> Vec<JobEnd> {
        self.ends.lock().expect("the ends").clone()
    }

    /// A kind that does as it is told.
    pub fn kind(self: &Arc<Self>, act: Act) -> JobDecl<()> {
        let diary = Arc::clone(self);
        JobDecl::new(PUBLISH, Obedient { act, diary })
    }

    /// The same, and it may cost money.
    pub fn priced(self: &Arc<Self>, act: Act, is_paid: bool) -> JobDecl<()> {
        let mut kind = self.kind(act);
        kind.spends_money = is_paid;
        kind
    }
}

struct Obedient {
    act: Act,
    diary: Arc<Diary>,
}

struct Noticed<'a>(&'a AtomicBool);

impl Drop for Noticed<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[async_trait]
impl JobHandler<()> for Obedient {
    #[expect(clippy::panic, reason = "one of the things a handler may do")]
    async fn run(&self, (): &(), job: &Job) -> Result<(), JobError> {
        let diary = &self.diary;
        let _noticed = Noticed(&diary.was_dropped);
        diary
            .attempts
            .lock()
            .expect("the attempts")
            .push(job.attempt);
        if matches!(self.act, Act::HangBeforeTheCall) {
            diary.reached.notify_one();
            std::future::pending::<()>().await;
        }
        diary.calls.lock().expect("the calls").push(job.record);
        match &self.act {
            Act::Work | Act::HangBeforeTheCall => Ok(()),
            Act::HangAfterTheCall => {
                diary.reached.notify_one();
                std::future::pending().await
            }
            Act::WaitAfterTheCall => {
                diary.reached.notify_one();
                diary.go_on.notified().await;
                Ok(())
            }
            Act::Fail(error) => Err(error.clone()),
            Act::Panic => panic!("as it was told"),
        }
    }

    async fn ended(&self, (): &(), _: &Job, end: &JobEnd) -> Result<(), JobError> {
        let mut deaf = self.diary.deaf.lock().expect("the number");
        if *deaf > 0 {
            *deaf -= 1;
            return Err(JobError::retry("it cannot listen"));
        }
        self.diary.ends.lock().expect("the ends").push(end.clone());
        Ok(())
    }
}
