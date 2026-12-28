// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite of `automation.series@1`, and the suite notices every fault that is planted into it.
#![expect(
    clippy::expect_used,
    unreachable_pub,
    reason = "a test stops where it fails, and nobody links to it"
)]

mod careless;
mod delivery;
mod fault;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use ever_pinler_approvals_api::Fingerprint;
use ever_pinler_automation_api::testing::made_up_mark;
use ever_pinler_automation_api::testing::series::{self, Bench, Group};
use ever_pinler_automation_api::{AutomationId, AutomationSeries, RunStep, SeriesWaits, StepId};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::record::{RecordKind, RecordRef};
use ever_pinler_people_api::SnapshotId;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, TEST_NOW, Transactions, two_workspaces};
use serde_json::Value;
use time::Duration;
use uuid::Uuid;

use careless::{Careless, FIRST};
use fault::{Fault, planted};

/// The fake and what a suite asks of it.
struct FakeBench {
    inner: Arc<Careless>,
    ids: AtomicU64,
}

impl FakeBench {
    fn with(fault: Fault) -> Self {
        Self {
            inner: Arc::new(Careless::with(fault)),
            ids: AtomicU64::new(1),
        }
    }

    fn next(&self) -> Uuid {
        CountedIds::nth(self.ids.fetch_add(1, Ordering::SeqCst))
    }

    fn has(&self, fault: Fault) -> bool {
        self.inner.has(fault)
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

fn record_of(module: &'static str, kind: &'static str, number: u64) -> RecordRef {
    let (module, kind) = (ModuleId::from_static(module), RecordKind::from_static(kind));
    RecordRef::new(module, kind, CountedIds::nth(number))
}

/// A row that nobody asked for.
fn told_too_early() -> SeriesWaits {
    SeriesWaits {
        automation_id: AutomationId(CountedIds::nth(9)),
        project_id: FIRST,
        record: record_of("campaigns", "row", 9),
        step: StepId::parse("b").expect("an id"),
        people: 3,
        to_come: 0,
        due_at: TEST_NOW + Duration::hours(1),
    }
}

/// The step as a careless series asks for it.
fn asked_carelessly(fault: Fault, number: u64, step: &mut RunStep, first: &RunStep) {
    match fault {
        Fault::NamesOneGroupForAll => step.group = first.group,
        Fault::ForgetsTheOwner => step.owner = None,
        Fault::ForgetsTheGroup => step.group = None,
        Fault::ForgetsWhatItSends => step.sends = None,
        Fault::NamesAStayForEachMail => {
            step.what_for = record_of("automation", "enrolment", number);
        }
        Fault::SendsUnderTheFirstYes => step.approval.clone_from(&first.approval),
        _ => {}
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn series(&self) -> Arc<dyn AutomationSeries> {
        self.inner.clone()
    }

    fn mark(&self, of: &Value) -> Fingerprint {
        made_up_mark(of)
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        ProjectId(self.next())
    }

    async fn add_snapshot(&self, workspace: &Workspace, project: ProjectId, people: u32) -> Group {
        let snapshot = SnapshotId(self.next());
        let mut people: Vec<ContactId> = (0..people).map(|_| ContactId(self.next())).collect();
        people.sort_unstable();
        let fake = &self.inner.inner;
        fake.know(workspace.id, project, snapshot, people.clone());
        Group { snapshot, people }
    }

    async fn pass(&self, hours: u32) {
        let inner = &self.inner.inner;
        match self.inner.fault {
            Fault::GoesAnHourEarly if hours > 0 => inner.pass(hours + 1),
            Fault::RestsTheClockInAPause if self.inner.is_paused.load(Ordering::SeqCst) => {}
            Fault::CatchesUp => {
                inner.pass(hours / 2);
                inner.pass(hours - hours / 2);
            }
            _ => inner.pass(hours),
        }
    }

    async fn told(&self, workspace: &Workspace) -> Vec<SeriesWaits> {
        let mut told = self.inner.inner.told(workspace.id);
        match self.inner.fault {
            Fault::TellsNobody => told.clear(),
            Fault::TellsTwice => told.extend(told.clone()),
            Fault::TellsOfEachMarkOnce => told.truncate(2),
            Fault::TellsWithoutPeople => told.iter_mut().for_each(|one| one.people = 0),
            Fault::TellsNotWhoIsToCome => told.iter_mut().for_each(|one| one.to_come = 0),
            Fault::TellsEverybody => return self.inner.inner.told(two_workspaces()[0].id),
            Fault::TellsAtOnce => told.push(told_too_early()),
            _ => {}
        }
        told
    }

    async fn asked(&self, workspace: &Workspace) -> Vec<RunStep> {
        let place = if self.has(Fault::AsksForEverybody) {
            two_workspaces()[0].id
        } else {
            workspace.id
        };
        let mut asked = self.inner.inner.asked(place);
        let Some(first) = asked.first().cloned() else {
            return asked;
        };
        for (number, step) in (1..).zip(&mut asked) {
            asked_carelessly(self.inner.fault, number, step, &first);
        }
        asked
    }

    async fn rewrite(&self, workspace: &Workspace, text: &str) {
        if !self.has(Fault::NeverLooksAgain) {
            self.inner.inner.rewrite(workspace.id, text);
        }
    }

    async fn write_back(&self, workspace: &Workspace, text: &str) {
        match self.inner.fault {
            Fault::NeverLooksAgain => {}
            Fault::ForgetsAYesForGood => self.inner.inner.rewrite(workspace.id, text),
            _ => self.inner.inner.write_back(workspace.id, text),
        }
    }

    async fn move_audience(&self, workspace: &Workspace, text: &str) {
        if !self.has(Fault::MissesAnotherAudience) {
            self.inner.inner.move_audience(workspace.id, text);
        }
    }

    async fn change_sender(&self, workspace: &Workspace, project: ProjectId) {
        if !self.has(Fault::MissesAnotherSender) {
            self.inner.inner.change_sender(workspace.id, project);
        }
    }

    async fn waits_in_line(&self, _: &Workspace, contact: ContactId, hours: u32) {
        self.inner.inner.waits_in_line(contact, hours);
    }

    async fn hand_over(&self, _: &Workspace, contact: ContactId) {
        self.inner.inner.hand_over(contact);
    }

    async fn lose_the_answer(&self, _: &Workspace, contact: ContactId) {
        if !self.has(Fault::WaitsForALostAnswer) {
            self.inner.inner.lose_the_answer(contact);
        }
    }

    async fn merge(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        goes: ContactId,
        stays: ContactId,
    ) {
        self.inner.merges(workspace, project, goes, stays).await;
    }

    async fn bounces(&self, workspace: &Workspace, project: ProjectId, contact: ContactId) {
        let fake = &self.inner.inner;
        if self.has(Fault::EndsBothAtABounce) {
            fake.answers(workspace.id, project, contact);
        } else {
            fake.bounces(workspace.id, project, contact);
        }
    }

    async fn answers(&self, workspace: &Workspace, project: ProjectId, contact: ContactId) {
        if !self.has(Fault::WritesToWhoAnswered) {
            self.inner.inner.answers(workspace.id, project, contact);
        }
    }

    async fn stop_sender(&self, workspace: &Workspace, project: ProjectId) {
        if !self.has(Fault::RunsWithoutASender) {
            self.inner.inner.stop_sender(workspace.id, project);
        }
    }
}

/// Runs every case with this fault, and answers the names of those that failed.
async fn failed(fault: Fault) -> Vec<&'static str> {
    macro_rules! run {
        ($($case:ident),+ $(,)?) => {{
            let mut failed = Vec::new();
            $(
                let bench = FakeBench::with(fault);
                let case = tokio::spawn(async move { series::$case(&bench).await });
                if case.await.is_err() {
                    failed.push(stringify!($case));
                }
            )+
            failed
        }};
    }
    run!(
        saving,
        starting,
        reading_the_first_yes,
        standing_in_a_plan,
        going,
        keeping_a_distance,
        telling_the_time,
        asking_the_owner,
        reading_the_yes,
        changing_a_text,
        changing_who_gets_it,
        changing_back,
        leaving_out,
        leaving_out_late,
        asking_each,
        pausing,
        pausing_by_itself,
        stopping_for_good,
        holding_the_line,
        not_knowing,
        at_different_places,
        one_person_twice,
        merging_who_is_through,
        merging_who_left,
        merging_what_is_sent,
        merging_too_soon,
        who_stands_where,
        asking_the_step,
        dropping_a_draft,
        undoing,
        keeping_apart,
        refusing,
    )
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(failed(Fault::None).await, [] as [&str; 0]);
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let mut unnoticed = Vec::new();
    for (fault, case) in planted() {
        let failed = failed(fault).await;
        println!("{fault:?} fails {failed:?}");
        if !failed.contains(&case) {
            unnoticed.push(format!("{fault:?} fails {failed:?}, not {case}"));
        }
    }
    assert!(unnoticed.is_empty(), "{unnoticed:#?}");
}
