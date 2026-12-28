// SPDX-License-Identifier: Apache-2.0
//! `automation.series@1` in memory.

mod person;
mod run;
mod said;
mod world;
mod zone;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_approvals_api::{Approval, Fingerprint, approval_outdated};
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_people_api::{SnapshotId, snapshot_not_found};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, TEST_NOW};
use serde::Serialize;
use serde_json::Value;
use time::{Duration, OffsetDateTime};

use self::run::{Run, Series};
use self::world::World;
use self::zone::Zone;
use crate::{
    AutomationId, AutomationSeries, ChangeSeries, LeaveOut, LeaveReason, LetGo, MailLeftOut,
    PageOfSeries, PausedFor, ReadSeries, RunStep, SaveSeries, Saved, Sends, SeriesAsItIs,
    SeriesChanged, SeriesNow, SeriesPerson, SeriesState, SeriesWaits, StartSeries, Started,
    StepStands, already_started, automation_not_found, check_automation, missing_in,
    wrong_time_zone,
};

/// A project of a workspace.
type Place = (WorkspaceId, ProjectId);

/// A mark for tests: another text has another one. The real ones are made by the library `approval-mark`.
#[must_use]
pub fn made_up_mark(of: &impl Serialize) -> Fingerprint {
    let text = serde_json::to_string(of).expect("JSON");
    let number = text.bytes().fold(7_u128, |number, byte| {
        number.wrapping_mul(1_000_003).wrapping_add(byte.into())
    });
    Fingerprint::parse(format!("{number:064x}")).expect("64 digits")
}

/// Whether this row belongs to the plan of this yes, by the made-up marks.
fn plan_holds(approval: &Approval, rows: &[Fingerprint], mine: &Value) -> bool {
    let is_the_plan = approval.covers().plan.as_ref() == Some(&made_up_mark(&rows));
    is_the_plan && rows.contains(&made_up_mark(mine))
}

fn count(some: impl Iterator) -> u32 {
    u32::try_from(some.count()).unwrap_or(u32::MAX)
}

#[derive(Debug, Clone)]
struct State {
    now: OffsetDateTime,
    snapshots: Vec<(Place, SnapshotId, Vec<ContactId>)>,
    world: World,
    series: Vec<Series>,
    told: Vec<(WorkspaceId, SeriesWaits)>,
    asked: Vec<(WorkspaceId, RunStep)>,
    made: u64,
}

/// Series without an engine and without mails: people go from step to step when a test lets time pass. Each mail names its
/// `text` in the settings, and the zones it knows are `UTC`, `Europe/Berlin`, `America/New_York` and `Australia/Sydney`. A copy
/// shares the same series.
#[derive(Debug, Clone)]
pub struct FakeSeries(Arc<Mutex<State>>);

impl Default for FakeSeries {
    fn default() -> Self {
        let state = State {
            now: TEST_NOW,
            snapshots: Vec::new(),
            world: World::default(),
            series: Vec::new(),
            told: Vec::new(),
            asked: Vec::new(),
            made: 0,
        };
        Self(Arc::new(Mutex::new(state)))
    }
}

impl FakeSeries {
    /// The project has a snapshot of these people from now on.
    pub fn know(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        snapshot: SnapshotId,
        people: Vec<ContactId>,
    ) {
        let mut state = self.state();
        state
            .snapshots
            .push(((workspace, project), snapshot, people));
    }

    /// Lets time pass and does what is due then. Nobody goes more than one step, however long it was.
    pub fn pass(&self, hours: u32) {
        self.state().pass(hours);
    }

    /// Every event of this workspace so far, in its order.
    #[must_use]
    pub fn told(&self, workspace: WorkspaceId) -> Vec<SeriesWaits> {
        of_workspace(&self.state().told, workspace)
    }

    /// Every mail that the step `emails.send` was asked to send for this workspace so far, in its order.
    #[must_use]
    pub fn asked(&self, workspace: WorkspaceId) -> Vec<RunStep> {
        of_workspace(&self.state().asked, workspace)
    }

    /// Somebody writes this text anew, so it has another mark.
    pub fn rewrite(&self, workspace: WorkspaceId, text: &str) {
        let mut state = self.state();
        let texts = &mut state.world.rewritten;
        *texts.entry((workspace, text.to_owned())).or_default() += 1;
    }

    /// Somebody takes the last change of this text back, so it has the mark it had before.
    pub fn write_back(&self, workspace: WorkspaceId, text: &str) {
        let mut state = self.state();
        let texts = &mut state.world.rewritten;
        let name = (workspace, text.to_owned());
        match texts.get_mut(&name) {
            Some(changes) if *changes > 1 => *changes -= 1,
            _ => drop(texts.remove(&name)),
        }
    }

    /// The mail with this text goes to another audience.
    pub fn move_audience(&self, workspace: WorkspaceId, text: &str) {
        let mut state = self.state();
        let moved = &mut state.world.moved;
        *moved.entry((workspace, text.to_owned())).or_default() += 1;
    }

    /// Somebody changes the sender of the project, so it has another mark.
    pub fn change_sender(&self, workspace: WorkspaceId, project: ProjectId) {
        let mut state = self.state();
        let senders = &mut state.world.senders;
        *senders.entry((workspace, project)).or_default() += 1;
    }

    /// Each mail to this person waits so many hours in the line from now on. With 0 it leaves at once again.
    pub fn waits_in_line(&self, contact: ContactId, hours: u32) {
        let mut state = self.state();
        state.world.lines.remove(&contact);
        if hours > 0 {
            state.world.lines.insert(contact, hours);
        }
    }

    /// The mail service takes the mail to this person that waits in the line. It leaves when its hours are over.
    pub fn hand_over(&self, contact: ContactId) {
        let mut state = self.state();
        state
            .series
            .iter_mut()
            .for_each(|one| one.hand_over(contact));
    }

    /// The answer about the mail that the mail service has for this person is lost for good.
    pub fn lose_the_answer(&self, contact: ContactId) {
        let mut state = self.state();
        let now = state.now;
        for series in &mut state.series {
            series.loses_the_answer(contact, now);
        }
    }

    /// Two people turn out to be one, and `stays` is the id they keep.
    pub fn merge(&self, workspace: WorkspaceId, goes: ContactId, stays: ContactId) {
        let mut state = self.state();
        state.world.merged.insert((workspace, goes), stays);
        let now = state.now;
        for series in &mut state.series {
            if series.place.0 == workspace {
                series.merge(goes, stays, now);
            }
        }
    }

    /// Somebody answers, and so leaves every series of the project.
    pub fn answers(&self, workspace: WorkspaceId, project: ProjectId, contact: ContactId) {
        self.leaves((workspace, project), contact, LeaveReason::Answered);
    }

    /// The address of this person takes no mail any more, and so they leave every series of the project.
    pub fn bounces(&self, workspace: WorkspaceId, project: ProjectId, contact: ContactId) {
        self.leaves((workspace, project), contact, LeaveReason::Bounced);
    }

    fn leaves(&self, place: Place, contact: ContactId, reason: LeaveReason) {
        let mut state = self.state();
        let now = state.now;
        for series in &mut state.series {
            if series.place == place {
                series.all_leave(Some(contact), reason.code(), now);
            }
        }
    }

    /// The sender of the project stops, so its series pause by themselves.
    pub fn stop_sender(&self, workspace: WorkspaceId, project: ProjectId) {
        let mut state = self.state();
        state.world.stopped.insert((workspace, project));
        state.pause_by_themselves();
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Everything is as before when the transaction is undone.
    fn undo_with(&self, transaction: &dyn Transaction, before: State) {
        let shared = self.clone();
        FakeTransaction::on_undo(transaction, move || *shared.state() = before);
    }

    /// Changes one series in the transaction of the caller.
    fn change<T>(
        &self,
        place: Place,
        record: &RecordRef,
        transaction: &dyn Transaction,
        change: impl FnOnce(&mut Series, &World, OffsetDateTime) -> Result<T, Problem>,
    ) -> Result<T, Problem> {
        let mut state = self.state();
        self.undo_with(transaction, state.clone());
        let State {
            now, world, series, ..
        } = &mut *state;
        change(find(series, place, record)?, world, *now)
    }
}

fn of_workspace<T: Clone>(all: &[(WorkspaceId, T)], workspace: WorkspaceId) -> Vec<T> {
    let theirs = all.iter().filter(|(whose, _)| *whose == workspace);
    theirs.map(|(_, one)| one.clone()).collect()
}

fn find<'a>(
    all: &'a mut [Series],
    place: Place,
    record: &RecordRef,
) -> Result<&'a mut Series, Problem> {
    let mut all = all.iter_mut();
    let found = all.find(|one| one.place == place && one.asked.record == *record);
    found.ok_or_else(automation_not_found)
}

/// The mark of a series that did not start.
fn mark_of(series: &Series, world: &World) -> Fingerprint {
    let mails = series.asked.mails.iter();
    let sends: Vec<Option<Sends>> = mails.map(|mail| world.sends(series.place, mail)).collect();
    made_up_mark(&series.asked.marked(&sends, series.stops))
}

impl State {
    fn pass(&mut self, hours: u32) {
        self.now += Duration::hours(hours.into());
        self.pause_by_themselves();
        for series in &mut self.series {
            let workspace = series.place.0;
            let near = series.come_near(&self.world, self.now);
            self.told
                .extend(near.into_iter().map(|one| (workspace, one)));
            let asked = series.go(&self.world, self.now);
            self.asked
                .extend(asked.into_iter().map(|one| (workspace, one)));
        }
    }

    fn pause_by_themselves(&mut self) {
        let stopped = &self.world.stopped;
        for series in &mut self.series {
            if stopped.contains(&series.place) {
                series.pause(PausedFor {
                    code: "sender-stopped".to_owned(),
                    why: "Its sender stopped.".to_owned(),
                    at: self.now,
                });
            }
        }
    }

    fn save(&mut self, place: Place, asked: SaveSeries) -> Answer<Result<Saved, Problem>> {
        let zone = Zone::read(&asked.time_zone).ok_or_else(|| wrong_time_zone(&asked.time_zone))?;
        let missing = missing_in(&asked.mails);
        let record = asked.record.clone();
        match find(&mut self.series, place, &record) {
            Ok(before) if before.run.is_some() => return Ok(Err(already_started())),
            Ok(before) => {
                before.asked = asked;
                before.zone = zone;
                before.state = SeriesState::Draft;
            }
            Err(_) => {
                self.made += 1;
                let automation = AutomationId(CountedIds::nth(0xA1_0000 + self.made));
                self.series
                    .push(Series::new(place, asked, zone, automation));
            }
        }
        let series = find(&mut self.series, place, &record).expect("it is there now");
        Ok(Ok(Saved {
            automation: series.automation,
            mark: mark_of(series, &self.world),
            missing,
        }))
    }

    fn start(
        &mut self,
        place: Place,
        asked: StartSeries,
        snapshot: SnapshotId,
    ) -> Result<Started, Problem> {
        let series = find(&mut self.series, place, &asked.record)?;
        let known = self
            .snapshots
            .iter()
            .find(|(whose, id, _)| (*whose, *id) == (place, snapshot));
        let people = known.map(|(_, _, people)| people);
        let started = |people: &Vec<ContactId>| Started {
            automation: series.automation,
            people: count(people.iter()),
        };
        if let Some(run) = &series.run {
            let is_the_same = run.approval == asked.approval;
            let again = people.filter(|_| is_the_same).map(started);
            return again.ok_or_else(already_started);
        }
        if series.state == SeriesState::Stopped {
            return Err(approval_outdated());
        }
        let missing = missing_in(&series.asked.mails);
        if !missing.is_empty() {
            return Err(check_automation(missing));
        }
        let people = people.ok_or_else(snapshot_not_found)?;
        let mails = series.asked.mails.iter();
        let sends: Vec<Sends> = mails
            .map(|mail| self.world.sends(place, mail).expect("a mail has a text"))
            .collect();
        let mark = mark_of(series, &self.world);
        let now = SeriesAsItIs {
            mark: &mark,
            sends: &sends,
            people: count(people.iter()),
        };
        asked.check_yes(&now, plan_holds)?;
        let started = started(people);
        let inside = series.lets_in(people, &self.world, self.now);
        series.state = SeriesState::Running;
        series.run = Some(Run {
            approval: asked.approval,
            snapshot,
            mark,
            sends,
            actor: asked.actor,
            people: inside,
        });
        Ok(started)
    }
}

#[async_trait]
impl AutomationSeries for FakeSeries {
    async fn save(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: SaveSeries,
    ) -> Answer<Result<Saved, Problem>> {
        asked.check()?;
        let place = (call.scope()?.workspace(), asked.project);
        let mut state = self.state();
        self.undo_with(transaction, state.clone());
        state.save(place, asked)
    }

    async fn start(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: StartSeries,
    ) -> Answer<Result<Started, Problem>> {
        let (snapshot, _) = asked.people()?;
        let place = (call.scope()?.workspace(), asked.project);
        let mut state = self.state();
        self.undo_with(transaction, state.clone());
        Ok(state.start(place, asked, snapshot))
    }

    async fn pause(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: ChangeSeries,
    ) -> Answer<Result<SeriesChanged, Problem>> {
        let place = (call.scope()?.workspace(), asked.project);
        Ok(
            self.change(place, &asked.record, transaction, |series, _, at| {
                Ok(series.pause(PausedFor {
                    code: "by-hand".to_owned(),
                    why: "Somebody paused it.".to_owned(),
                    at,
                }))
            }),
        )
    }

    async fn go_on(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: ChangeSeries,
    ) -> Answer<Result<SeriesChanged, Problem>> {
        let place = (call.scope()?.workspace(), asked.project);
        Ok(
            self.change(place, &asked.record, transaction, |series, _, _| {
                Ok(series.go_on())
            }),
        )
    }

    async fn stop(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: ChangeSeries,
    ) -> Answer<Result<SeriesChanged, Problem>> {
        let place = (call.scope()?.workspace(), asked.project);
        Ok(
            self.change(place, &asked.record, transaction, |series, _, now| {
                Ok(series.stop(now))
            }),
        )
    }

    async fn let_go(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: LetGo,
    ) -> Answer<Result<StepStands, Problem>> {
        let place = (call.scope()?.workspace(), asked.project);
        let record = asked.record.clone();
        Ok(
            self.change(place, &record, transaction, |series, world, _| {
                series.let_go(asked, world)
            }),
        )
    }

    async fn leave_out(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: LeaveOut,
    ) -> Answer<Result<MailLeftOut, Problem>> {
        let place = (call.scope()?.workspace(), asked.project);
        let record = asked.record.clone();
        Ok(
            self.change(place, &record, transaction, |series, world, now| {
                series.leave_out(asked, world, now)
            }),
        )
    }

    async fn read(&self, call: &Call, asked: ReadSeries) -> Answer<Result<SeriesNow, Problem>> {
        let place = (call.scope()?.workspace(), asked.project);
        let state = &mut *self.state();
        let series = find(&mut state.series, place, &asked.record);
        Ok(series.map(|one| one.now(mark_of(one, &state.world), &state.world)))
    }

    async fn people(
        &self,
        call: &Call,
        asked: PageOfSeries,
    ) -> Answer<Result<Vec<SeriesPerson>, Problem>> {
        asked.check()?;
        let place = (call.scope()?.workspace(), asked.project);
        let state = &mut *self.state();
        let series = find(&mut state.series, place, &asked.record);
        Ok(series.map(|one| one.page(&asked)))
    }
}
