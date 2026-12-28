// SPDX-License-Identifier: Apache-2.0
//! Events and audit entries against a real database: they are there with the change, and every consumer gets its own.
#![expect(
    clippy::expect_used,
    unreachable_pub,
    reason = "a test stops where it fails, and nobody links to it"
)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::{Clock, FixedClock};
use ever_pinler_core::id::{EventId, IdGenerator, SystemIds};
use ever_pinler_core::name::{AuditType, EventType, ModuleId, RecordKind, TaskName};
use ever_pinler_core::record::{Cause, RecordRef};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_db::{Db, DbErr, workspaces};
use ever_pinler_events::{
    Audience, AuditDecl, AuditEntry, AuditTable, ConsumerDecl, Door, Event, EventConsumer,
    EventEnvelope, EventTable, ModuleAudit, ModuleEvents, deliveries, forget_events, migration_set,
};
use ever_pinler_jobs::{JobError, JobTable, Switches, Worker, WorkerSettings};
use ever_pinler_test_utils::{CountedIds, TEST_NOW, operator_of, test_clock, two_workspaces};
use schemars::JsonSchema;
use sea_orm::entity::prelude::*;
use sea_orm::{FromQueryResult, QuerySelect};
use serde::{Deserialize, Serialize};
use time::Duration;

const PINS: ModuleId = ModuleId::from_static("pins");
const BOARDS: ModuleId = ModuleId::from_static("boards");
const MOVED: AuditType = AuditType::from_static("pins.pin.moved");

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
struct PinMoved {
    pin_id: Uuid,
}

impl Event for PinMoved {
    const TYPE: EventType = EventType::from_static("pins.pin.moved.v1");
    const DESCRIPTION: &'static str = "A pin went to another board.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.pin_id)
    }
}

mod tables {
    /// A table of which a test reads a few columns.
    macro_rules! table {
        ($module:ident, $table:literal, { $($field:ident: $type:ty),* }) => {
            pub mod $module {
                use sea_orm::entity::prelude::*;

                #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
                #[sea_orm(table_name = $table)]
                pub struct Model {
                    #[sea_orm(primary_key, auto_increment = false)]
                    pub id: Uuid,
                    $(pub $field: $type,)*
                }

                #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
                pub enum Relation {}

                impl ActiveModelBehavior for ActiveModel {}
            }
        };
    }

    table!(events, "host_events", { workspace_id: Option<Uuid> });
    table!(jobs, "host_jobs", { module: String, state: String, ending: Option<String> });
    table!(audit, "host_audit", { module: String, actor: String, door: String, record: Option<Uuid>, details: Json });
    table!(installation_audit, "host_installation_audit", { actor: String });
}

/// Keeps what it got, and may refuse it.
#[derive(Default)]
struct Inbox {
    got: Mutex<Vec<(PinMoved, EventId)>>,
    causes: Mutex<Vec<Option<Cause>>>,
    refuses: Mutex<Vec<JobError>>,
}

impl Inbox {
    fn refusing(error: JobError) -> Arc<Self> {
        let refuses = Mutex::new(vec![error]);
        Arc::new(Self {
            refuses,
            ..Self::default()
        })
    }

    fn got(&self) -> Vec<(PinMoved, EventId)> {
        self.got.lock().expect("the list").clone()
    }
}

struct Takes(Arc<Inbox>);

#[async_trait]
impl EventConsumer<(), PinMoved> for Takes {
    async fn consume(
        &self,
        (): &(),
        event: PinMoved,
        envelope: &EventEnvelope,
    ) -> Result<(), JobError> {
        let causes = &mut self.0.causes.lock().expect("the list");
        causes.push(envelope.cause.clone());
        let got = (event, envelope.id);
        self.0.got.lock().expect("the list").push(got);
        match self.0.refuses.lock().expect("the list").pop() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

fn consumer(name: &'static str, inbox: &Arc<Inbox>) -> ConsumerDecl<()> {
    let takes = Takes(Arc::clone(inbox));
    ConsumerDecl::of::<PinMoved>(TaskName::from_static(name), takes)
}

/// Whether the module `boards` is on.
struct Boards(AtomicBool);

#[async_trait]
impl Switches for Boards {
    async fn is_on(&self, _: &TenantScope, module: &ModuleId) -> Result<bool, DbErr> {
        Ok(*module != BOARDS || self.0.load(Ordering::SeqCst))
    }
}

/// A server with two consumers of the module `boards` and one of the module `pins` itself.
struct Bench {
    _database: TestDatabase,
    db: Db,
    clock: Arc<FixedClock>,
    boards: Arc<Boards>,
    events: ModuleEvents,
    audit: ModuleAudit,
    worker: Worker,
}

impl Bench {
    async fn with(first: &Arc<Inbox>, second: &Arc<Inbox>, own: &Arc<Inbox>) -> Self {
        let sets = [ever_pinler_jobs::migration_set(), migration_set()];
        let database = TestDatabase::migrated(sets).await;
        let txn = database.owner().await.txn().await.expect("a transaction");
        for workspace in two_workspaces() {
            let added = workspaces::add(&txn, &workspace, TEST_NOW).await;
            added.expect("a workspace");
        }
        txn.commit().await.expect("the workspaces are there");

        let db = database.app().await;
        let clock = Arc::new(test_clock());
        let time: Arc<dyn Clock> = Arc::<FixedClock>::clone(&clock);
        let ids: Arc<dyn IdGenerator> = Arc::new(SystemIds);
        let jobs = JobTable::new(db.clone(), Arc::clone(&time), Arc::clone(&ids));
        let of_boards = || vec![consumer("first", first), consumer("second", second)];
        let of_pins = || vec![consumer("own", own)];
        let outbox = EventTable::new(Arc::new(jobs.clone()))
            .with(&BOARDS, &of_boards())
            .and_then(|table| table.with(&PINS, &of_pins()))
            .expect("names in order");
        let types = vec![PinMoved::TYPE];
        let events = ModuleEvents::new(
            Arc::new(outbox),
            PINS,
            types,
            Arc::clone(&time),
            Arc::clone(&ids),
        );
        let log = AuditTable::new(Arc::clone(&time), ids);
        let moved = AuditDecl::new(MOVED, "Moved a pin");
        let audit = ModuleAudit::new(Arc::new(log), PINS, vec![moved.entry_type]);
        let boards = Arc::new(Boards(AtomicBool::new(true)));
        let switches = Arc::clone(&boards);
        let deliver = |consumers| deliveries(&db, consumers).expect("names in order");
        let forget = vec![forget_events(db.clone(), time)];
        let worker = Worker::new(jobs, switches, WorkerSettings::default())
            .with(&BOARDS, &(), deliver(of_boards()), Vec::new())
            .with(&PINS, &(), deliver(of_pins()), Vec::new())
            .with(&ever_pinler_jobs::HOST, &(), Vec::new(), forget);
        assert_eq!(worker.problems().len(), 0);
        Self {
            _database: database,
            db,
            clock,
            boards,
            events,
            audit,
            worker,
        }
    }

    /// Moves a pin in the first workspace.
    async fn move_pin(&self) -> (PinMoved, EventId) {
        self.move_pin_because(None).await
    }

    async fn move_pin_because(&self, cause: Option<Cause>) -> (PinMoved, EventId) {
        let scope = TenantScope::for_workspace(two_workspaces()[0].id);
        let txn = self.db.tenant_txn(&scope).await.expect("a transaction");
        let txn = txn.caused_by(cause);
        let moved = PinMoved {
            pin_id: CountedIds::nth(7),
        };
        let id = self.events.emit(&txn, &moved).await.expect("an event");
        txn.commit().await.expect("the pin is moved");
        (moved, id)
    }

    async fn run(&self) -> usize {
        self.worker.run_due_jobs().await.expect("an answer")
    }

    async fn all<E: EntityTrait>(&self) -> Vec<E::Model>
    where
        E::Model: FromQueryResult + Send + Sync,
    {
        let txn = self.db.plain_txn().await.expect("a transaction");
        E::find().all(txn.conn()).await.expect("the rows")
    }
}

#[tokio::test]
async fn each_consumer_gets_an_event_whatever_the_others_do_with_it() {
    let fails = Inbox::refusing(JobError::Permanent("it is too big".to_owned()));
    let stumbles = Inbox::refusing(JobError::retry("the site is away"));
    let own = Arc::<Inbox>::default();
    let bench = Bench::with(&fails, &stumbles, &own).await;
    let moved = bench.move_pin().await;

    assert_eq!(bench.run().await, 3);
    bench.clock.advance(Duration::minutes(1));
    assert_eq!(bench.run().await, 1);
    bench.clock.advance(Duration::days(1));
    assert_eq!(bench.run().await, 0);

    assert_eq!(stumbles.got(), vec![moved.clone(); 2]);
    assert_eq!((fails.got(), own.got()), (vec![moved.clone()], vec![moved]));
    // The one that failed for good stays for whoever looks for the reason.
    let jobs = bench.all::<tables::jobs::Entity>().await;
    let left: Vec<_> = jobs.iter().map(|job| job.ending.as_deref()).collect();
    assert_eq!(left, [Some("failed")]);
}

#[tokio::test]
async fn a_consumer_reads_what_caused_the_change() {
    let [first, second, own] = [(); 3].map(|()| Arc::<Inbox>::default());
    let bench = Bench::with(&first, &second, &own).await;
    let automation = RecordRef::new(
        ModuleId::from_static("automation"),
        RecordKind::from_static("automation"),
        CountedIds::nth(3),
    );
    let before = Cause::by(automation.clone(), None);
    let cause = Cause::by(automation, Some(&before));
    bench.move_pin_because(Some(cause.clone())).await;
    assert_eq!(bench.run().await, 3);
    bench.move_pin().await;
    assert_eq!(bench.run().await, 3);
    let got = own.causes.lock().expect("the list").clone();
    assert_eq!(got, [Some(cause), None]);
}

#[tokio::test]
async fn an_event_is_there_exactly_when_the_change_is() {
    let inbox = Arc::<Inbox>::default();
    let bench = Bench::with(&inbox, &inbox, &inbox).await;
    let txn = bench.db.plain_txn().await.expect("a transaction");
    let moved = PinMoved {
        pin_id: CountedIds::nth(7),
    };
    bench.events.emit(&txn, &moved).await.expect("an event");
    txn.rollback().await.expect("the change is gone");
    assert_eq!(bench.all::<tables::events::Entity>().await.len(), 0);
    assert_eq!(bench.run().await, 0);
}

#[tokio::test]
async fn a_module_that_is_off_does_not_get_the_events_of_that_time() {
    let [first, second, own] = [(); 3].map(|()| Arc::<Inbox>::default());
    let bench = Bench::with(&first, &second, &own).await;
    bench.boards.0.store(false, Ordering::SeqCst);
    bench.move_pin().await;
    assert_eq!(bench.run().await, 3);
    bench.boards.0.store(true, Ordering::SeqCst);
    bench.clock.advance(Duration::days(1));
    assert_eq!(bench.run().await, 0);

    assert_eq!((first.got().len(), second.got().len()), (0, 0));
    assert_eq!(own.got().len(), 1);
    let jobs = bench.all::<tables::jobs::Entity>().await;
    let marks: Vec<_> = jobs
        .iter()
        .map(|job| (job.module.as_str(), job.ending.as_deref()))
        .collect();
    assert_eq!(marks, [("boards", Some("skipped")); 2]);

    let after = bench.move_pin().await;
    assert_eq!(bench.run().await, 3);
    assert_eq!(first.got(), [after]);
}

#[tokio::test]
async fn events_are_forgotten_after_a_month() {
    let inbox = Arc::<Inbox>::default();
    let bench = Bench::with(&inbox, &inbox, &inbox).await;
    bench.move_pin().await;
    for (days, left) in [(30, 1), (1, 0)] {
        bench.clock.advance(Duration::days(days));
        let ran = bench.worker.run_due_tasks().await;
        ran.expect("an answer");
        let events = bench.all::<tables::events::Entity>().await;
        assert_eq!(events.len(), left);
    }
}

#[tokio::test]
async fn an_audit_entry_says_who_changed_what_and_only_to_its_workspace() {
    let inbox = Arc::<Inbox>::default();
    let bench = Bench::with(&inbox, &inbox, &inbox).await;
    let [acme, birch] = two_workspaces();
    let pin = CountedIds::nth(7);
    let entry = AuditEntry::by_caller(MOVED, &operator_of(&acme), Door::Api)
        .about(pin)
        .detail("from", "ideas");

    let scope = TenantScope::for_workspace(acme.id);
    let txn = bench.db.tenant_txn(&scope).await.expect("a transaction");
    let written = bench.audit.write(&txn, entry.clone()).await;
    written.expect("the entry is written");
    txn.commit().await.expect("the change is kept");
    let txn = bench.db.tenant_txn(&scope).await.expect("a transaction");
    bench.audit.write(&txn, entry).await.expect("the same");
    txn.rollback().await.expect("the change is gone");
    let txn = bench.db.plain_txn().await.expect("a transaction");
    let entry = AuditEntry::by_platform(MOVED);
    bench.audit.write(&txn, entry).await.expect("an entry");
    txn.commit().await.expect("the change is kept");

    for (workspace, entries) in [(acme, 1), (birch, 0)] {
        let scope = TenantScope::for_workspace(workspace.id);
        let txn = bench.db.tenant_txn(&scope).await.expect("a transaction");
        let found = tables::audit::Entity::find().limit(5).all(txn.conn()).await;
        let found = found.expect("the entries");
        assert_eq!(found.len(), entries);
        for entry in found {
            let who = (entry.actor.as_str(), entry.door.as_str());
            assert_eq!(who, ("operator-key", "api"));
            assert_eq!((entry.module.as_str(), entry.record), ("pins", Some(pin)));
            assert_eq!(entry.details, serde_json::json!({ "from": "ideas" }));
        }
    }
    let of_installation = bench.all::<tables::installation_audit::Entity>().await;
    assert_eq!(of_installation.len(), 1);
    assert_eq!(of_installation[0].actor, "platform");
}
