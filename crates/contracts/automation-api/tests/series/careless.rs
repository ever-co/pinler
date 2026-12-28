// SPDX-License-Identifier: Apache-2.0
//! The fake with one fault planted into it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use async_trait::async_trait;
use ever_pinler_approvals_api::{Approval, Covers, Fingerprint, GoOn, People};
use ever_pinler_automation_api::testing::{FakeSeries, made_up_mark};
use ever_pinler_automation_api::{
    AutomationId, AutomationSeries, ChangeSeries, LeaveOut, LetGo, MAX_SERIES_PAGE, MailLeftOut,
    MailNow, PageOfSeries, PersonStands, ReadSeries, SaveSeries, Saved, Sends, SeriesChanged,
    SeriesNow, SeriesPerson, SeriesState, SeriesWait, StartSeries, Started, StepId, StepStands,
    already_started, not_running,
};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_inbox_api::GroupId;
use ever_pinler_people_api::SnapshotId;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, TEST_NOW, call_in, two_workspaces};
use serde_json::{Map, Value};
use time::Duration;
use time::macros::datetime;

use crate::fault::{Fault, Method, Part};

/// The project a bench makes first.
pub const FIRST: ProjectId = ProjectId(CountedIds::nth(1));

/// What the careless one remembers.
#[derive(Default)]
pub struct Notes {
    /// The careless mark for each real one.
    marks: BTreeMap<Fingerprint, Fingerprint>,
    /// What was saved first.
    first: Option<Saved>,
    /// The snapshot of the last start.
    snapshot: Option<SnapshotId>,
    /// How many people stood at a mail when its owner said yes to it, or left it out.
    were_there: BTreeMap<StepId, u32>,
}

pub struct Careless {
    pub inner: FakeSeries,
    pub fault: Fault,
    pub notes: Mutex<Notes>,
    pub starts: AtomicU64,
    pub is_paused: AtomicBool,
    pub held: AtomicU32,
}

/// The same yes with something else in it.
fn changed(approval: &Approval, change: impl FnOnce(&mut Covers)) -> Approval {
    let mut covers = approval.covers().clone();
    change(&mut covers);
    let mark = approval.fingerprint().clone();
    Approval::issue(covers, mark, approval.by().clone(), approval.at())
}

/// Lets a call work in the transaction of the caller, or in one of its own, which stays whatever happens to that one.
macro_rules! work {
    ($self:ident.$method:ident($call:expr, $transaction:expr, $asked:expr), $which:expr) => {{
        if $self.has(Fault::KeepsAfterAnUndo($which)) {
            let own = FakeTransaction::begin();
            let answer = $self.inner.$method($call, &own, $asked).await;
            own.keep();
            answer
        } else {
            $self.inner.$method($call, $transaction, $asked).await
        }
    }};
}

impl Careless {
    pub fn with(fault: Fault) -> Self {
        Self {
            inner: FakeSeries::default(),
            fault,
            notes: Mutex::default(),
            starts: AtomicU64::new(0),
            is_paused: AtomicBool::new(false),
            held: AtomicU32::new(0),
        }
    }

    pub fn has(&self, fault: Fault) -> bool {
        self.fault == fault
    }

    fn notes(&self) -> MutexGuard<'_, Notes> {
        self.notes.lock().expect("a free lock")
    }

    /// Where the careless one looks, instead of where it was asked.
    fn place(&self, method: Method, call: &Call, project: &mut ProjectId) -> Call {
        if self.has(Fault::FromAnotherProject(method)) {
            *project = FIRST;
        }
        if self.has(Fault::FromAnotherWorkspace(method)) {
            return call_in(&two_workspaces()[0]);
        }
        call.clone()
    }

    /// The series as it is, for a fault that needs to know it.
    async fn now(&self, call: &Call, project: ProjectId, record: &RecordRef) -> Option<SeriesNow> {
        let asked = ReadSeries {
            project,
            record: record.clone(),
        };
        self.inner.read(call, asked).await.ok()?.ok()
    }

    async fn state(&self, call: &Call, asked: &ChangeSeries) -> Option<SeriesState> {
        let now = self.now(call, asked.project, &asked.record).await;
        now.map(|now| now.state)
    }

    /// The mark of a careless one that leaves something out of it.
    async fn mark(&self, call: &Call, asked: &SaveSeries, real: Fingerprint) -> Fingerprint {
        let (in_all, in_mails): (&[&str], &[&str]) = match self.fault {
            Fault::MarksWithoutWaits => (&[], &["wait"]),
            Fault::MarksWithoutTexts => (&["sends"], &["with"]),
            Fault::MarksWithoutAsking => (&[], &["asks_owner"]),
            Fault::MarksWithoutTheRecord => (&["record"], &[]),
            Fault::MarksWithoutTheZone => (&["time_zone"], &[]),
            Fault::MarksWithoutTheGroup => (&[], &["group"]),
            _ => return real,
        };
        let now = self.now(call, asked.project, &asked.record).await;
        let mails = now.expect("it was saved").mails;
        let sends: Vec<Option<Sends>> = mails
            .into_iter()
            .map(|mail| mail.as_it_is.map(|now| now.sends))
            .collect();
        let mut made_of = serde_json::to_value(asked.marked(&sends, 0)).expect("JSON");
        let all = made_of.as_object_mut().expect("an object");
        forget(all, in_all);
        let mails = all["mails"].as_array_mut().expect("mails");
        for mail in mails.iter_mut().filter_map(Value::as_object_mut) {
            forget(mail, in_mails);
        }
        let mark = made_up_mark(&made_of);
        self.notes().marks.insert(real, mark.clone());
        mark
    }

    /// What the careless one hears when somebody saves a series.
    fn hears(&self, asked: &mut SaveSeries) {
        if self.has(Fault::CountsInUtc) || self.has(Fault::TakesAnyZone) {
            "UTC".clone_into(&mut asked.time_zone);
        }
        let is_sydney = asked.time_zone == "Australia/Sydney";
        for (number, mail) in asked.mails.iter_mut().enumerate() {
            match (self.fault, &mut mail.wait) {
                (Fault::TakesOneGroupTwice, _) => {
                    mail.group = GroupId(CountedIds::nth(0xF0_0000 + number as u64));
                }
                (Fault::TakesTheSecondOfTwo, Some(SeriesWait::Days { days: 34, .. }))
                    if is_sydney =>
                {
                    let at = datetime!(2026-04-04 16:30 UTC);
                    mail.wait = Some(SeriesWait::Until { at });
                }
                (Fault::TakesOneIdTwice, _) => {
                    mail.id = StepId::parse(format!("x{number}")).expect("an id");
                }
                (Fault::NeverAsks, _) => mail.asks_owner = false,
                (Fault::WaitsForWhatIsOver, Some(SeriesWait::Until { at })) if *at < TEST_NOW => {
                    *at = TEST_NOW + Duration::days(3);
                }
                (Fault::CountsDaysAsHours, Some(SeriesWait::Days { days, .. })) => {
                    mail.wait = Some(SeriesWait::Hours(*days * 24));
                }
                (Fault::IgnoresTheTimeOfDay, Some(SeriesWait::Days { at, .. })) => *at = None,
                _ => {}
            }
        }
    }

    /// The yes to the whole series as the careless one reads it.
    async fn reads_the_yes(&self, call: &Call, asked: &mut StartSeries) {
        let Some(now) = self.now(call, asked.project, &asked.record).await else {
            return;
        };
        if self.takes_the_plan(asked, &now) {
            asked.approval = changed(&asked.approval, |covers| {
                covers.plan = Some(now.mark.clone());
            });
            asked.in_plan = None;
        }
        match self.fault {
            Fault::ForgetsThePlan => asked.in_plan = None,
            Fault::ForgetsToAskEach => {
                asked.approval = changed(&asked.approval, |covers| covers.go_on = GoOn::All);
            }
            Fault::TakesAnySnapshot => {
                let workspace = call.scope().expect("a workspace").workspace();
                if let Ok((snapshot, _)) = asked.people() {
                    self.inner
                        .know(workspace, asked.project, snapshot, Vec::new());
                }
            }
            Fault::TakesAnyFirst(part) if part != Part::Plan => {
                asked.approval = with_right(&asked.approval, part, &now.mark, &now.mails, None);
            }
            _ => {}
        }
    }

    /// Whether the careless one takes the plan of this yes as the right one.
    fn takes_the_plan(&self, asked: &StartSeries, now: &SeriesNow) -> bool {
        let Some(row) = &asked.in_plan else {
            return self.has(Fault::TakesAnyFirst(Part::Plan));
        };
        match self.fault {
            Fault::TakesAnyRow => true,
            Fault::ForgetsTheRows => {
                row.mine.get("mark").and_then(Value::as_str) == Some(now.mark.as_str())
            }
            Fault::TakesTheRowOfAnother => {
                let approved = asked.approval.covers().plan.as_ref();
                let is_the_plan = approved == Some(&made_up_mark(&row.rows));
                is_the_plan && row.rows.contains(&made_up_mark(&row.mine))
            }
            _ => false,
        }
    }

    fn started(
        &self,
        started: Answer<Result<Started, Problem>>,
        before: Option<SeriesState>,
    ) -> Answer<Result<Started, Problem>> {
        let anyhow = Started {
            automation: AutomationId(CountedIds::nth(9)),
            people: 3,
        };
        let is_wrong = match &started {
            Ok(Err(problem)) => match self.fault {
                Fault::StartsTwice => problem.code == "already_started",
                Fault::StartsUnfinished => problem.code == "validation_failed",
                Fault::StartsWhatWasStopped => before == Some(SeriesState::Stopped),
                _ => false,
            },
            Err(mistake) => self.has(Fault::TakesAYesForNobody) && mistake.code == "wrong_people",
            Ok(Ok(_)) => false,
        };
        if is_wrong { Ok(Ok(anyhow)) } else { started }
    }

    /// What the careless one says about a change that the real one did not make.
    fn says(&self, method: Method, mut changed: SeriesChanged) -> SeriesChanged {
        changed.state = match (self.fault, method, changed.state) {
            (Fault::PausesADraft, Method::Pause, SeriesState::Draft) => SeriesState::Paused,
            (Fault::BeginsAgainAfterTheStop, Method::GoOn, SeriesState::Stopped) => {
                SeriesState::Running
            }
            (Fault::StopsWhatIsThrough, _, SeriesState::Finished) => SeriesState::Stopped,
            (_, _, state) => state,
        };
        if self.has(Fault::CountsWhatIsGone(method)) {
            changed.taken_back += changed.handed_over;
            changed.handed_over = 0;
        }
        changed
    }

    /// Whether the careless one takes an answer about a mail that the real one refused.
    fn takes_it_anyway(&self, problem: &Problem, state: Option<SeriesState>) -> bool {
        match self.fault {
            Fault::KnowsEveryStep => problem.message == "Step was not found.",
            Fault::AnswersBeforeTheStart => state == Some(SeriesState::Draft),
            Fault::AnswersAfterTheStop => state == Some(SeriesState::Stopped),
            _ => false,
        }
    }

    /// Lets go every mail of the series, each with the right yes.
    async fn lets_all_go(&self, call: &Call, transaction: &dyn Transaction, asked: &LetGo) {
        let now = self.now(call, asked.project, &asked.record).await;
        for mail in now.map_or_default(|now| now.mails) {
            let mut one = LetGo {
                step: mail.id,
                ..asked.clone()
            };
            self.reads_every_yes(call, &mut one).await;
            let answer = self.inner.let_go(call, transaction, one).await;
            answer.expect("an answer").expect("a step");
        }
    }

    /// Puts what is right into each part of a yes to a mail.
    async fn reads_every_yes(&self, call: &Call, asked: &mut LetGo) {
        for part in [Part::Plan, Part::Texts, Part::Sender, Part::People] {
            self.reads_the_yes_to_a_mail(call, asked, part).await;
        }
    }

    /// Puts what is right into this part of a yes to a mail.
    async fn reads_the_yes_to_a_mail(&self, call: &Call, asked: &mut LetGo, part: Part) {
        let now = self.now(call, asked.project, &asked.record).await;
        let mails = now.map_or_default(|now| now.mails);
        let its = mails.iter().find(|mail| mail.id == asked.step);
        let Some(mail) = its.and_then(|mail| mail.as_it_is.as_ref()) else {
            return;
        };
        let snapshot = self.notes().snapshot;
        let its: Vec<MailNow> = its.cloned().into_iter().collect();
        asked.approval = with_right(&asked.approval, part, &mail.mark, &its, snapshot);
    }

    /// Lets the mail service take everything that waits in the line, so that a change comes too late for it.
    async fn hands_everything_over(&self, call: &Call, project: ProjectId, record: &RecordRef) {
        let asked = PageOfSeries {
            project,
            record: record.clone(),
            after: None,
            limit: MAX_SERIES_PAGE,
        };
        let people = self.inner.people(call, asked).await;
        for person in people.expect("an answer").unwrap_or_default() {
            self.inner.hand_over(person.contact);
        }
    }

    /// Where this person stands in the series of the first rows.
    async fn stands_of(
        &self,
        call: &Call,
        project: ProjectId,
        contact: ContactId,
    ) -> Vec<PersonStands> {
        let mut stands = Vec::new();
        for number in 1..=4 {
            let asked = PageOfSeries {
                project,
                record: row(number),
                after: None,
                limit: MAX_SERIES_PAGE,
            };
            let people = self.inner.people(call, asked).await;
            let people = people.expect("an answer").unwrap_or_default();
            let theirs = people.into_iter().filter(|one| one.contact == contact);
            stands.extend(theirs.map(|one| one.stands));
        }
        stands
    }

    /// Two ids become one person, as the careless one sees it.
    pub async fn merges(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        goes: ContactId,
        stays: ContactId,
    ) {
        let call = call_in(workspace);
        let one = self.stands_of(&call, project, goes).await;
        let other = self.stands_of(&call, project, stays).await;
        let any = |is: fn(&PersonStands) -> bool| one.iter().chain(&other).any(is);
        let misses_it = match self.fault {
            Fault::WritesTwiceToOne => true,
            Fault::ForgetsWhoIsThrough => any(|one| matches!(one, PersonStands::Finished { .. })),
            Fault::ForgetsWhoAnswered => {
                any(|one| matches!(one, PersonStands::Left { code, .. } if code == "answered"))
            }
            Fault::ForgetsWhatIsUnderWay => {
                any(|one| matches!(one, PersonStands::OnItsWay { .. }))
                    && any(|one| matches!(one, PersonStands::WaitsFor { .. }))
            }
            Fault::ForgetsTheLaterMail => one.iter().zip(&other).any(|both| match both {
                (
                    PersonStands::WaitsFor { step, at },
                    PersonStands::WaitsFor {
                        step: same,
                        at: other,
                    },
                ) => step == same && at != other,
                _ => false,
            }),
            _ => false,
        };
        if misses_it {
            return;
        }
        if self.has(Fault::LetsBothMailsGo) {
            self.inner.hand_over(goes);
            self.inner.hand_over(stays);
        }
        self.inner.merge(workspace.id, goes, stays);
    }

    /// Remembers how many people stand at this mail now.
    async fn notes_who_is_there(
        &self,
        call: &Call,
        project: ProjectId,
        record: &RecordRef,
        step: &StepId,
    ) {
        let now = self.now(call, project, record).await;
        let mails = now.map_or_default(|now| now.mails);
        if let Some(mail) = mails.iter().find(|mail| mail.id == *step) {
            let there = mail.waiting;
            self.notes().were_there.insert(step.clone(), there);
        }
    }

    /// What the careless one tells about the people of a series.
    fn tells_the_people(&self, now: &mut SeriesNow) {
        let people = &mut now.people;
        match self.fault {
            Fault::CountsEveryStart => {
                let starts = self.starts.load(Ordering::SeqCst);
                people.came_in *= u32::try_from(starts).expect("a few");
            }
            Fault::KeepsThemInside if now.state == SeriesState::Stopped => {
                people.inside = people.came_in;
            }
            Fault::CountsTwoIdsAsTwo => {
                let not_in: u32 = people.not_in.values().sum();
                people.came_in += not_in;
            }
            Fault::HidesWhoDidNotComeIn => people.not_in.clear(),
            _ => {}
        }
    }

    /// What the careless one tells about one mail.
    fn tells_a_mail(&self, mail: &mut MailNow) {
        let left_out: u32 = mail.left_out.values().sum();
        let were_there = self.notes().were_there.get(&mail.id).copied();
        let were_there = were_there.unwrap_or(u32::MAX);
        match self.fault {
            Fault::HidesTheNext => mail.next_at = None,
            Fault::HidesWhoIsToCome => mail.to_come = 0,
            Fault::HidesWhatNobodyKnows => mail.not_known = 0,
            Fault::CountsTheUnknownAsSent => mail.sent += std::mem::take(&mut mail.not_known),
            Fault::CountsLeftOutAsSent => mail.sent += left_out,
            Fault::ForgetsWhyItIsLeftOut => mail.left_out_for = None,
            Fault::LetsGoWhoIsThere => mail.sent = mail.sent.min(were_there),
            Fault::LeavesOutWhoIsThere if left_out > were_there => {
                mail.sent += left_out - were_there;
                let numbers = mail.left_out.values_mut();
                numbers.for_each(|number| *number = were_there);
            }
            Fault::LosesWhatItHeld if mail.sent > 0 => {
                let lost = self.held.load(Ordering::SeqCst);
                mail.sent = mail.sent.saturating_sub(lost);
            }
            _ => {}
        }
    }
}

/// A record of the module that owns the series.
fn row(number: u64) -> RecordRef {
    let (module, kind) = (
        ModuleId::from_static("campaigns"),
        RecordKind::from_static("row"),
    );
    RecordRef::new(module, kind, CountedIds::nth(0x5E1_0000 + number))
}

fn forget(object: &mut Map<String, Value>, names: &[&str]) {
    for name in names {
        object.remove(*name);
    }
}

/// The same yes with what is right in this part of it.
fn with_right(
    approval: &Approval,
    part: Part,
    mark: &Fingerprint,
    mails: &[MailNow],
    snapshot: Option<SnapshotId>,
) -> Approval {
    let sends = || mails.iter().filter_map(|mail| mail.as_it_is.as_ref());
    changed(approval, |covers| match part {
        Part::Plan => covers.plan = Some(mark.clone()),
        Part::Texts => {
            covers.texts = sends().flat_map(|now| now.sends.texts.clone()).collect();
        }
        Part::Sender => {
            covers.sender = sends().next().map(|now| now.sends.sender.mark.clone());
        }
        Part::People => {
            let before = match &covers.people {
                Some(People::Snapshot { snapshot, .. }) => Some(SnapshotId(*snapshot)),
                _ => None,
            };
            covers.people = snapshot.or(before).map(|snapshot| People::Snapshot {
                snapshot: snapshot.0,
                count: u32::MAX,
            });
        }
    })
}

#[async_trait]
impl AutomationSeries for Careless {
    async fn save(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: SaveSeries,
    ) -> Answer<Result<Saved, Problem>> {
        let call = &self.place(Method::Save, call, &mut asked.project);
        let first = self.notes().first.clone();
        if let (Fault::KeepsTheFirst, Some(first)) = (self.fault, first) {
            return Ok(Ok(first));
        }
        self.hears(&mut asked);
        if self.has(Fault::KeepsADraftStopped) {
            let now = self.now(call, asked.project, &asked.record).await;
            if now.is_some_and(|now| now.state == SeriesState::Stopped) {
                return Ok(Err(already_started()));
            }
        }
        let saved = work!(self.save(call, transaction, asked.clone()), Method::Save)?;
        let mut saved = match saved {
            Ok(saved) => saved,
            Err(_) if self.has(Fault::ChangesWhatRuns) => Saved {
                automation: AutomationId(CountedIds::nth(9)),
                mark: made_up_mark(&asked.mails),
                missing: Vec::new(),
            },
            Err(refused) => return Ok(Err(refused)),
        };
        saved.mark = self.mark(call, &asked, saved.mark).await;
        if self.has(Fault::MakesAnotherOne) {
            let number = self.starts.fetch_add(1, Ordering::SeqCst);
            saved.automation = AutomationId(CountedIds::nth(0xF_0000 + number));
        }
        if self.has(Fault::HidesWhatIsMissing) {
            saved.missing.clear();
        }
        self.notes().first = Some(saved.clone());
        Ok(Ok(saved))
    }

    async fn start(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: StartSeries,
    ) -> Answer<Result<Started, Problem>> {
        let call = &self.place(Method::Start, call, &mut asked.project);
        self.reads_the_yes(call, &mut asked).await;
        let before = self.now(call, asked.project, &asked.record).await;
        if let Ok((snapshot, _)) = asked.people() {
            self.notes().snapshot = Some(snapshot);
        }
        let started = work!(self.start(call, transaction, asked), Method::Start);
        self.starts.fetch_add(1, Ordering::SeqCst);
        self.started(started, before.map(|now| now.state))
    }

    async fn pause(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: ChangeSeries,
    ) -> Answer<Result<SeriesChanged, Problem>> {
        let call = &self.place(Method::Pause, call, &mut asked.project);
        let before = self.state(call, &asked).await;
        if self.has(Fault::OnlySaysPaused) && before == Some(SeriesState::Running) {
            return Ok(Ok(only_says(SeriesState::Paused)));
        }
        if self.has(Fault::RefusesASecondPause) && before == Some(SeriesState::Paused) {
            return Ok(Err(not_running()));
        }
        if self.has(Fault::ForgetsTheLine(Method::Pause)) {
            self.hands_everything_over(call, asked.project, &asked.record)
                .await;
        }
        let changed = work!(self.pause(call, transaction, asked), Method::Pause)?;
        self.is_paused.store(true, Ordering::SeqCst);
        if let Ok(changed) = &changed {
            self.held.fetch_add(changed.taken_back, Ordering::SeqCst);
        }
        Ok(changed.map(|changed| self.says(Method::Pause, changed)))
    }

    async fn go_on(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: ChangeSeries,
    ) -> Answer<Result<SeriesChanged, Problem>> {
        let call = &self.place(Method::GoOn, call, &mut asked.project);
        let changed = work!(self.go_on(call, transaction, asked), Method::GoOn)?;
        let was_paused = self.is_paused.swap(false, Ordering::SeqCst);
        if was_paused && self.has(Fault::MakesUpForThePause) {
            self.inner.pass(24);
            self.inner.pass(24);
        }
        Ok(changed.map(|changed| self.says(Method::GoOn, changed)))
    }

    async fn stop(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: ChangeSeries,
    ) -> Answer<Result<SeriesChanged, Problem>> {
        let call = &self.place(Method::Stop, call, &mut asked.project);
        if self.has(Fault::OnlySaysStopped) {
            return Ok(Ok(only_says(SeriesState::Stopped)));
        }
        if self.has(Fault::ForgetsTheLine(Method::Stop)) {
            self.hands_everything_over(call, asked.project, &asked.record)
                .await;
        }
        let changed = work!(self.stop(call, transaction, asked), Method::Stop)?;
        Ok(changed.map(|changed| self.says(Method::Stop, changed)))
    }

    async fn let_go(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: LetGo,
    ) -> Answer<Result<StepStands, Problem>> {
        let call = &self.place(Method::LetGo, call, &mut asked.project);
        match self.fault {
            Fault::TakesOneYesForAll => self.lets_all_go(call, transaction, &asked).await,
            Fault::TakesEveryYes => self.reads_every_yes(call, &mut asked).await,
            Fault::TakesAnyYes(part) => {
                self.reads_the_yes_to_a_mail(call, &mut asked, part).await;
            }
            Fault::LetsGoWhoIsThere => {
                self.notes_who_is_there(call, asked.project, &asked.record, &asked.step)
                    .await;
            }
            _ => {}
        }
        let now = self.now(call, asked.project, &asked.record).await;
        let stands = work!(self.let_go(call, transaction, asked), Method::LetGo)?;
        if self.has(Fault::SendsAtTheYes) {
            self.inner.pass(71);
        }
        Ok(match stands {
            Ok(_) if self.has(Fault::TheLastAnswerCounts) => Ok(StepStands::Goes),
            Err(problem) if self.takes_it_anyway(&problem, now.map(|now| now.state)) => {
                Ok(StepStands::Goes)
            }
            stands => stands,
        })
    }

    async fn leave_out(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: LeaveOut,
    ) -> Answer<Result<MailLeftOut, Problem>> {
        let call = &self.place(Method::LeaveOut, call, &mut asked.project);
        let now = self.now(call, asked.project, &asked.record).await;
        let state = now.as_ref().map(|now| now.state);
        let somebody_left = now.as_ref().is_some_and(|now| !now.people.left.is_empty());
        let mails = now.map_or_default(|now| now.mails);
        let mail = mails.iter().find(|mail| mail.id == asked.step);
        let asks = mail.is_none_or(|mail| mail.stands == StepStands::Asks);
        let anyhow = |stands| MailLeftOut {
            stands,
            taken_back: 0,
            handed_over: 0,
        };
        match self.fault {
            Fault::LeavesOutOnlyWhatAsks if !asks => return Ok(Ok(anyhow(StepStands::Goes))),
            Fault::StopsAtALeftOut => {
                let paused = ChangeSeries {
                    project: asked.project,
                    record: asked.record.clone(),
                    actor: Actor::LocalOwner,
                };
                let paused = self.inner.pause(call, transaction, paused).await;
                paused.expect("an answer").expect("a series");
            }
            Fault::ForgetsTheLine(Method::LeaveOut) => {
                self.hands_everything_over(call, asked.project, &asked.record)
                    .await;
            }
            Fault::LeavesOutWhoIsThere => {
                self.notes_who_is_there(call, asked.project, &asked.record, &asked.step)
                    .await;
            }
            _ => {}
        }
        let left_out = work!(self.leave_out(call, transaction, asked), Method::LeaveOut)?;
        Ok(match left_out {
            Ok(_) if self.has(Fault::TheLastAnswerCounts) => Ok(anyhow(StepStands::LeftOut)),
            Ok(_) if self.has(Fault::WaitsForWhoLeft) && somebody_left => {
                Ok(anyhow(StepStands::LeftOut))
            }
            Ok(left_out) if self.has(Fault::CountsWhatIsGone(Method::LeaveOut)) => {
                Ok(MailLeftOut {
                    taken_back: left_out.taken_back + left_out.handed_over,
                    handed_over: 0,
                    ..left_out
                })
            }
            Err(problem) if self.takes_it_anyway(&problem, state) => {
                Ok(anyhow(StepStands::LeftOut))
            }
            left_out => left_out,
        })
    }

    async fn read(&self, call: &Call, mut asked: ReadSeries) -> Answer<Result<SeriesNow, Problem>> {
        let call = &self.place(Method::Read, call, &mut asked.project);
        let mut now = match self.inner.read(call, asked).await? {
            Ok(now) => now,
            Err(refused) => return Ok(Err(refused)),
        };
        if let Some(careless) = self.notes().marks.get(&now.mark) {
            now.mark = careless.clone();
        }
        self.tells_the_people(&mut now);
        now.mails
            .iter_mut()
            .for_each(|mail| self.tells_a_mail(mail));
        match (self.fault, &mut now.paused) {
            (Fault::ReadsInAnyOrder, _) => now.mails.sort_by(|one, other| one.id.cmp(&other.id)),
            (Fault::NeverFinishes, _) if now.state == SeriesState::Finished => {
                now.state = SeriesState::Running;
            }
            (Fault::HidesWhyItIsPaused, paused) => *paused = None,
            (Fault::SaysItWasByHand, Some(paused)) => "by-hand".clone_into(&mut paused.code),
            (Fault::HidesWhatIsMissing, _) => now.missing.clear(),
            _ => {}
        }
        Ok(Ok(now))
    }

    async fn people(
        &self,
        call: &Call,
        mut asked: PageOfSeries,
    ) -> Answer<Result<Vec<SeriesPerson>, Problem>> {
        let call = &self.place(Method::People, call, &mut asked.project);
        match self.fault {
            Fault::TakesAnyPage => asked.limit = asked.limit.clamp(1, MAX_SERIES_PAGE),
            Fault::IgnoresThePage => asked.after = None,
            _ => {}
        }
        let mut people = match self.inner.people(call, asked).await? {
            Ok(people) => people,
            Err(refused) => return Ok(Err(refused)),
        };
        match self.fault {
            Fault::ListsBackwards => people.reverse(),
            Fault::ListsOnlyWhoIsInside => {
                people.retain(|one| !matches!(one.stands, PersonStands::Left { .. }));
            }
            Fault::HidesTheLine => people.iter_mut().for_each(hide_the_line),
            _ => {}
        }
        Ok(Ok(people))
    }
}

const fn only_says(state: SeriesState) -> SeriesChanged {
    SeriesChanged {
        state,
        taken_back: 0,
        handed_over: 0,
    }
}

fn hide_the_line(person: &mut SeriesPerson) {
    if let PersonStands::OnItsWay { step } = &person.stands {
        let step: BTreeSet<StepId> = [step.clone()].into();
        for step in step {
            person.stands = PersonStands::WaitsFor { step, at: TEST_NOW };
        }
    }
}
