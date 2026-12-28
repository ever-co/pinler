// SPDX-License-Identifier: Apache-2.0
//! Events that may leave, against a real database: who listens to them, and the list that never skips one.
#![expect(
    clippy::expect_used,
    reason = "a test stops where it fails, and nobody links to it"
)]

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::{Clock, FixedClock};
use ever_pinler_core::id::{EventId, IdGenerator, SystemIds, WorkspaceId};
use ever_pinler_core::name::{EventType, ModuleId, TaskName};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_db::{Db, DbErr, HostPlan as _, TenantTxn, Txn, workspaces};
use ever_pinler_events::{
    AskLeaving, Audience, Event, EventDecl, EventEnvelope, EventHandler, EventPlace, EventTable,
    EventsPlan, LeavingPage, ListenerDecl, ModuleEvents, Question, hearings, migration_set,
};
use ever_pinler_jobs::{JobError, JobTable, Switches, Worker, WorkerSettings};
use ever_pinler_test_utils::{CountedIds, TEST_NOW, test_clock, two_workspaces};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;
use uuid::Uuid;

const PINS: ModuleId = ModuleId::from_static("pins");
const TELLS: ModuleId = ModuleId::from_static("tells");

/// An event a test sends, as these types differ only in their names and in who may receive them.
macro_rules! event {
    ($name:ident, $type:literal, $audiences:expr) => {
        #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
        #[serde(rename_all = "camelCase")]
        struct $name {
            project_id: Uuid,
            pin_id: Uuid,
        }

        impl Event for $name {
            const TYPE: EventType = EventType::from_static($type);
            const DESCRIPTION: &'static str = "Something happened to a pin.";
            const AUDIENCES: &'static [Audience] = $audiences;

            fn record(&self) -> Option<Uuid> {
                Some(self.pin_id)
            }
        }
    };
}

event!(
    PinSold,
    "pins.pin.sold.v1",
    &[Audience::Parts, Audience::Webhooks]
);
event!(PinLost, "pins.pin.lost.v1", &[Audience::Webhooks]);
event!(
    PinMoved,
    "pins.pin.moved.v1",
    &[Audience::Parts, Audience::WebApp]
);

const BOATS: Uuid = CountedIds::nth(1);
const TRAINS: Uuid = CountedIds::nth(2);

/// Who listens: it says whether it wants an event, and keeps what it gets.
#[derive(Default)]
struct Ear {
    wants: AtomicBool,
    asked: AtomicUsize,
    got: Mutex<Vec<EventEnvelope>>,
    fails_first: AtomicBool,
}

impl Ear {
    fn got(&self) -> Vec<EventId> {
        let got = self.got.lock().expect("the list");
        got.iter().map(|event| event.id).collect()
    }

    fn asked(&self) -> usize {
        self.asked.swap(0, Ordering::SeqCst)
    }
}

struct Asks(Arc<Ear>);

#[async_trait]
impl Question for Asks {
    async fn wants(
        &self,
        txn: &Txn,
        workspace: WorkspaceId,
        event: &EventEnvelope,
    ) -> Result<bool, DbErr> {
        assert_eq!(txn.workspace(), Some(workspace));
        assert_eq!(event.workspace, Some(workspace));
        self.0.asked.fetch_add(1, Ordering::SeqCst);
        Ok(self.0.wants.load(Ordering::SeqCst))
    }
}

struct Hears(Arc<Ear>);

#[async_trait]
impl EventHandler<()> for Hears {
    async fn handle(&self, (): &(), envelope: &EventEnvelope) -> Result<(), JobError> {
        if self.0.fails_first.swap(false, Ordering::SeqCst) {
            return Err(JobError::retry("the first time it is busy"));
        }
        self.0.got.lock().expect("the list").push(envelope.clone());
        Ok(())
    }
}

fn listener(ear: &Arc<Ear>) -> ListenerDecl<()> {
    let name = TaskName::from_static("hear");
    let (asks, hears) = (Asks(Arc::clone(ear)), Hears(Arc::clone(ear)));
    ListenerDecl::new(name, Audience::Webhooks, asks, hears)
}

struct AlwaysOn;

#[async_trait]
impl Switches for AlwaysOn {
    async fn is_on(&self, _: &TenantScope, _: &ModuleId) -> Result<bool, DbErr> {
        Ok(true)
    }
}

/// A module that sends events, and another one that listens to those that may leave.
struct Bench {
    database: TestDatabase,
    db: Db,
    clock: Arc<FixedClock>,
    sends: ModuleEvents,
    reads: ModuleEvents,
    ear: Arc<Ear>,
    worker: Worker,
}

impl Bench {
    async fn new() -> Self {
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
        let ear = Arc::<Ear>::default();
        let declared = vec![
            EventDecl::of::<PinSold>(),
            EventDecl::of::<PinLost>(),
            EventDecl::of::<PinMoved>(),
        ];
        let types = declared.iter().map(|one| one.event_type.clone()).collect();
        let table = EventTable::new(Arc::new(jobs.clone()))
            .with_events(declared)
            .with_listeners(&TELLS, &[listener(&ear)])
            .expect("names in order");
        let table = Arc::new(table);
        let events = |module, types| {
            ModuleEvents::new(
                Arc::<EventTable>::clone(&table),
                module,
                types,
                Arc::clone(&time),
                Arc::clone(&ids),
            )
        };
        let (sends, reads) = (events(PINS, types), events(TELLS, Vec::new()).hearing());
        let hearing = hearings(&db, vec![listener(&ear)]).expect("names in order");
        let worker = Worker::new(jobs, Arc::new(AlwaysOn), WorkerSettings::default()).with(
            &TELLS,
            &(),
            hearing,
            Vec::new(),
        );
        assert_eq!(worker.problems().len(), 0);
        Self {
            database,
            db,
            clock,
            sends,
            reads,
            ear,
            worker,
        }
    }

    async fn txn_in(&self, workspace: WorkspaceId) -> TenantTxn {
        let scope = TenantScope::for_workspace(workspace);
        self.db.tenant_txn(&scope).await.expect("a transaction")
    }

    /// A transaction in the first workspace.
    async fn txn(&self) -> TenantTxn {
        self.txn_in(two_workspaces()[0].id).await
    }

    async fn sold(&self, txn: &Txn, project: Uuid) -> EventId {
        let sold = PinSold {
            project_id: project,
            pin_id: CountedIds::nth(7),
        };
        self.sends.emit(txn, &sold).await.expect("an event")
    }

    async fn sold_now(&self, project: Uuid) -> EventId {
        let txn = self.txn().await;
        let id = self.sold(&txn, project).await;
        txn.commit().await.expect("the pin is sold");
        id
    }

    async fn run(&self) -> usize {
        self.worker.run_due_jobs().await.expect("an answer")
    }

    async fn page_in(
        &self,
        workspace: WorkspaceId,
        ask: &AskLeaving,
    ) -> Result<Option<LeavingPage>, DbErr> {
        let txn = self.txn_in(workspace).await;
        let page = self.reads.leaving_after(&txn, ask).await?;
        txn.commit().await?;
        Ok(page)
    }

    async fn page(&self, ask: &AskLeaving) -> LeavingPage {
        let page = self.page_in(two_workspaces()[0].id, ask).await;
        page.expect("an answer").expect("a place of this list")
    }
}

fn from(place: EventPlace) -> AskLeaving {
    AskLeaving {
        after: place,
        types: Vec::new(),
        project: None,
        most: 200,
    }
}

fn ids(page: &LeavingPage) -> Vec<EventId> {
    page.events.iter().map(|event| event.id).collect()
}

#[tokio::test]
async fn a_listener_gets_every_event_for_its_audience_that_it_wants() {
    let bench = Bench::new().await;
    bench.ear.wants.store(true, Ordering::SeqCst);
    let txn = bench.txn().await;
    let sold = bench.sold(&txn, BOATS).await;
    let lost = PinLost {
        project_id: BOATS,
        pin_id: CountedIds::nth(8),
    };
    let lost = bench.sends.emit(&txn, &lost).await.expect("an event");
    let moved = PinMoved {
        project_id: BOATS,
        pin_id: CountedIds::nth(9),
    };
    bench.sends.emit(&txn, &moved).await.expect("an event");
    txn.commit().await.expect("the changes are kept");

    assert_eq!(bench.ear.asked(), 2, "nobody asks about one that stays");
    bench.ear.fails_first.store(true, Ordering::SeqCst);
    assert_eq!(bench.run().await, 2);
    bench.clock.advance(time::Duration::minutes(1));
    assert_eq!(bench.run().await, 1, "it is tried again as every delivery");
    let got: BTreeSet<_> = bench.ear.got().into_iter().collect();
    assert_eq!(got, BTreeSet::from([sold, lost]));
}

#[tokio::test]
async fn an_event_nobody_wants_costs_one_question_and_no_job() {
    let bench = Bench::new().await;
    bench.sold_now(BOATS).await;
    assert_eq!(bench.ear.asked(), 1);
    assert_eq!(bench.run().await, 0);

    // One of the installation itself is of no workspace, so nobody outside may want it.
    bench.ear.wants.store(true, Ordering::SeqCst);
    let txn = bench.db.plain_txn().await.expect("a transaction");
    bench.sold(&txn, BOATS).await;
    txn.commit().await.expect("the change is kept");
    assert_eq!((bench.ear.asked(), bench.run().await), (0, 0));
}

#[tokio::test]
async fn an_event_is_read_again_by_its_id_only_where_it_happened_and_only_if_it_may_leave() {
    let bench = Bench::new().await;
    let txn = bench.txn().await;
    let first = bench.sold(&txn, BOATS).await;
    let second = bench.sold(&txn, TRAINS).await;
    let moved = PinMoved {
        project_id: BOATS,
        pin_id: CountedIds::nth(9),
    };
    let stays = bench.sends.emit(&txn, &moved).await.expect("an event");
    txn.commit().await.expect("the changes are kept");

    let asked = [second, stays, first, EventId(CountedIds::nth(99))];
    let txn = bench.txn().await;
    let read = bench.reads.leaving(&txn, &asked).await.expect("events");
    let found: Vec<_> = read.iter().map(|event| event.id).collect();
    assert_eq!(found, [first, second]);
    assert_eq!(read[0].data["projectId"], BOATS.to_string());
    let elsewhere = bench.txn_in(two_workspaces()[1].id).await;
    let read = bench.reads.leaving(&elsewhere, &asked).await;
    assert_eq!(read, Ok(Vec::new()));

    // A module that does not listen cannot read what others sent.
    let refused = bench.sends.leaving(&txn, &asked).await;
    let log = "pins does not listen to the events that leave";
    assert_eq!(refused, Err(DbErr::Custom(log.to_owned())));
}

#[tokio::test]
async fn the_list_goes_on_from_a_place_and_passes_what_was_not_asked_for() {
    let bench = Bench::new().await;
    let mut sold = Vec::new();
    for project in [BOATS, TRAINS, BOATS, TRAINS, TRAINS] {
        sold.push(bench.sold_now(project).await);
    }
    let two = AskLeaving {
        most: 2,
        ..from(EventPlace::START)
    };
    let first = bench.page(&two).await;
    assert_eq!((ids(&first), first.more), (sold[..2].to_vec(), true));
    let rest = bench.page(&from(first.place)).await;
    assert_eq!((ids(&rest), rest.more), (sold[2..].to_vec(), false));
    let nothing = bench.page(&from(rest.place)).await;
    assert_eq!((ids(&nothing), nothing.place), (Vec::new(), rest.place));

    let of_boats = AskLeaving {
        project: Some(BOATS),
        ..from(EventPlace::START)
    };
    let boats = bench.page(&of_boats).await;
    assert_eq!(ids(&boats), [sold[0], sold[2]]);
    assert_eq!((boats.place, boats.more), (rest.place, false));
    let of_lost = AskLeaving {
        types: vec![PinLost::TYPE],
        ..from(EventPlace::START)
    };
    let lost = bench.page(&of_lost).await;
    assert_eq!((ids(&lost), lost.place), (Vec::new(), rest.place));

    // The other workspace has a list of its own.
    let birch = two_workspaces()[1].id;
    let start = from(EventPlace::START);
    let other = bench.page_in(birch, &start).await.expect("an answer");
    let empty = LeavingPage {
        events: Vec::new(),
        place: EventPlace::START,
        more: false,
    };
    assert_eq!(other, Some(empty));
    let beyond = bench.page_in(birch, &from(rest.place)).await;
    assert_eq!(beyond, Ok(None), "that list never came so far");
}

#[tokio::test]
async fn a_long_list_is_numbered_part_by_part() {
    let bench = Bench::new().await;
    let txn = bench.txn().await;
    let mut sold = Vec::new();
    for _ in 0..1_100 {
        sold.push(bench.sold(&txn, BOATS).await);
    }
    txn.commit().await.expect("the changes are kept");
    let (mut place, mut read) = (EventPlace::START, Vec::new());
    loop {
        let ask = AskLeaving {
            most: 700,
            ..from(place)
        };
        let page = bench.page(&ask).await;
        read.extend(ids(&page));
        place = page.place;
        if !page.more {
            break;
        }
    }
    assert_eq!(read, sold);
}

#[tokio::test]
async fn an_event_of_a_change_that_took_long_is_not_skipped() {
    let bench = Bench::new().await;
    let slow = bench.txn().await;
    let from_before = bench.sold(&slow, BOATS).await;
    let quick = bench.sold_now(BOATS).await;
    assert!(from_before < quick, "it was written first");

    let page = bench.page(&from(EventPlace::START)).await;
    assert_eq!((ids(&page), page.more), (vec![quick], false));
    slow.commit().await.expect("the change is kept at last");
    let page = bench.page(&from(page.place)).await;
    assert_eq!(ids(&page), [from_before]);
}

/// Twenty write ten thousand events, many of them in transactions that stay open for a while, and some that are undone.
/// Two programs ask all the time, each from its own place.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn whoever_asks_while_others_write_gets_each_event_once() {
    const WRITERS: usize = 20;
    const EACH: usize = 500;
    let bench = Arc::new(Bench::new().await);
    let mut writers = JoinSet::new();
    for writer in 0..WRITERS {
        let bench = Arc::clone(&bench);
        writers.spawn(async move {
            let mut kept = Vec::new();
            while kept.len() < EACH {
                let at_once = (writer + kept.len()) % 7 + 1;
                let txn = bench.txn().await;
                let mut sold = Vec::new();
                for _ in 0..at_once.min(EACH - kept.len()) {
                    sold.push(bench.sold(&txn, BOATS).await);
                    tokio::task::yield_now().await;
                }
                txn.commit().await.expect("the change is kept");
                kept.extend(sold);
                if kept.len().is_multiple_of(5) {
                    let undone = bench.txn().await;
                    bench.sold(&undone, BOATS).await;
                    undone.rollback().await.expect("the change is undone");
                }
            }
            kept
        });
    }
    let is_over = Arc::new(AtomicBool::new(false));
    let mut readers = JoinSet::new();
    for _ in 0..2 {
        let (bench, is_over) = (Arc::clone(&bench), Arc::clone(&is_over));
        readers.spawn(async move {
            let (mut place, mut read) = (EventPlace::START, Vec::new());
            loop {
                let was_over = is_over.load(Ordering::SeqCst);
                let page = bench.page(&from(place)).await;
                read.extend(ids(&page));
                place = page.place;
                if was_over && !page.more {
                    return read;
                }
            }
        });
    }
    let mut sold = Vec::new();
    for kept in writers.join_all().await {
        sold.extend(kept);
    }
    is_over.store(true, Ordering::SeqCst);
    sold.sort_unstable();
    assert_eq!(sold.len(), WRITERS * EACH);
    let both = readers.join_all().await;
    assert_eq!(both[0], both[1], "both read the same list");
    for mut read in both {
        read.sort_unstable();
        assert!(read == sold, "{} read of {}", read.len(), sold.len());
    }
}

#[tokio::test]
async fn events_that_move_to_another_workspace_come_after_what_was_read_there() {
    let bench = Bench::new().await;
    let [acme, birch] = two_workspaces();
    let from_acme = bench.sold_now(BOATS).await;
    bench.page(&from(EventPlace::START)).await;
    let txn = bench.txn_in(birch.id).await;
    let own = bench.sold(&txn, TRAINS).await;
    txn.commit().await.expect("the change is kept");
    let start = from(EventPlace::START);
    let read = bench.page_in(birch.id, &start).await.expect("an answer");
    let read = read.expect("a place of this list");
    assert_eq!(ids(&read), [own]);

    let owner = bench.database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let moved = EventsPlan.relocate(&txn, acme.id, birch.id).await;
    moved.expect("the events moved");
    txn.commit().await.expect("the move is kept");
    let next = bench.page_in(birch.id, &from(read.place)).await;
    let next = next.expect("an answer").expect("a place of this list");
    assert_eq!(ids(&next), [from_acme]);
    let left = bench.page(&from(EventPlace::START)).await;
    assert_eq!((ids(&left), left.place), (Vec::new(), EventPlace::START));
}
