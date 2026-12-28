// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite, and the suite notices each fault planted into it.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ever_pinler_automation_api::testing::conformance::{self, Bench};
use ever_pinler_automation_api::testing::{FakeAutomations, MadeUp, MailStands, Told};
use ever_pinler_automation_api::{
    AutomationEnrol, AutomationId, Enrol, EnrolmentId, EnrolmentLeft, EnrolmentStarted, KEY_LENGTH,
    Leave, LeaveFrom, LeaveReason, Left, Stands,
};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_people_api::person_not_found;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, Transactions, call_in, two_workspaces};

/// The project a bench makes first.
const FIRST: ProjectId = ProjectId(CountedIds::nth(1));

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    LetsInTwice,
    SaysTheyAreNew,
    TakesAnyKeyTwice,
    KeepsWhoCameIn,
    KeepsWhoLeft,
    HidesTheLine,
    LeavesEveryAutomation,
    LeavesEveryAudience,
    LeavesNoAudience,
    LeavesOne,
    LeavesTheMails,
    TakesMailsBackAtOnce,
    CountsWhatIsGone,
    TellsNobody,
    TellsTheWrongReason,
    TellsWhatWasUndone,
    TellsOfTheLine,
    LetsTwoInAtOnce,
    EndsTwiceAtOnce,
    KeepsTwoStaysOfOne,
    MergesOnlyWhoIsInside,
    EndsBothForAnyReason,
    ForgetsWhatIsUnderWay,
    ForgetsTheOldId,
    LetsEverybodyBack,
    LetsNobodyBack,
    EnrolsFromAnotherProject,
    EnrolsFromAnotherWorkspace,
    LeavesFromAnotherProject,
    LeavesFromAnotherWorkspace,
    LetsStrangersIn,
    LetsInWhileOff,
    LetsNobodyOutWhileOff,
    TakesAnyLength,
}

struct Automations {
    inner: FakeAutomations,
    fault: Fault,
    /// Every automation there is, for [`Fault::MergesOnlyWhoIsInside`].
    made: Mutex<Vec<AutomationId>>,
    /// The automations that were switched off, for [`Fault::LetsNobodyOutWhileOff`].
    off: Mutex<Vec<AutomationId>>,
    /// The most mails that ever waited for somebody, for [`Fault::LeavesTheMails`].
    most_mails: Mutex<HashMap<ContactId, usize>>,
    /// Whether somebody left, also in a transaction that was undone, for [`Fault::TakesMailsBackAtOnce`].
    somebody_left: AtomicBool,
    /// Everything that was ever told, also in a transaction that was undone, for [`Fault::TellsWhatWasUndone`].
    ever_told: Mutex<Vec<Told>>,
    /// Who waits in line, for [`Fault::TellsOfTheLine`].
    in_line: Mutex<Vec<Told>>,
    /// The ids that went in a merge, for [`Fault::ForgetsTheOldId`].
    old_ids: Mutex<Vec<ContactId>>,
}

impl Automations {
    fn first_workspace() -> Call {
        call_in(&two_workspaces()[0])
    }

    fn hear(&self, call: &Call) -> Answer<()> {
        let told = self.inner.told(call.scope()?.workspace());
        let mut ever = self.ever_told.lock().expect("a free lock");
        for one in told {
            if !ever.contains(&one) {
                ever.push(one);
            }
        }
        Ok(())
    }

    /// Whether they are inside. Another request can go on before the answer is used.
    async fn looks_first(&self, automation: AutomationId, contact: ContactId) -> bool {
        let is_inside = self.inner.inside(automation).contains(&contact);
        tokio::task::yield_now().await;
        is_inside
    }

    /// Whether they came into anything and did not leave it. Another request can go on before the answer is used.
    async fn is_somewhere(&self, call: &Call, contact: ContactId) -> Answer<bool> {
        let told = self.inner.told(call.scope()?.workspace());
        let is_theirs = |one: &&Told| match one {
            Told::Started(one) => one.contact_id == contact,
            Told::Left(one) => one.contact_id == contact,
        };
        let is_inside = told.iter().filter(is_theirs).count() % 2 == 1;
        tokio::task::yield_now().await;
        Ok(is_inside)
    }

    async fn everywhere(&self, call: &Call, asked: &Leave) -> Answer<Result<Left, Problem>> {
        let own = FakeTransaction::begin();
        let left = self.inner.leave(call, &own, asked.clone()).await;
        own.keep();
        left
    }
}

#[async_trait]
impl AutomationEnrol for Automations {
    async fn enrol(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: Enrol,
    ) -> Answer<Result<Stands, Problem>> {
        let mut call = call.clone();
        let is_old = self
            .old_ids
            .lock()
            .expect("a free lock")
            .contains(&asked.contact);
        match self.fault {
            Fault::ForgetsTheOldId if is_old => return Ok(Err(person_not_found())),
            Fault::EnrolsFromAnotherProject => asked.project = FIRST,
            Fault::EnrolsFromAnotherWorkspace => call = Self::first_workspace(),
            Fault::LetsStrangersIn => {
                let workspace = call.scope()?.workspace();
                self.inner.know(workspace, asked.project, asked.contact);
            }
            Fault::TakesAnyLength => {
                asked.key = asked.key.chars().take(KEY_LENGTH).collect();
                if asked.key.is_empty() {
                    "none".clone_into(&mut asked.key);
                }
            }
            Fault::KeepsWhoCameIn => {
                let own = FakeTransaction::begin();
                let stands = self.inner.enrol(&call, &own, asked).await;
                own.keep();
                return stands;
            }
            _ => {}
        }
        let was_inside = match self.fault {
            Fault::LetsTwoInAtOnce => self.looks_first(asked.automation, asked.contact).await,
            _ => true,
        };
        let stands = self.inner.enrol(&call, transaction, asked.clone()).await;
        self.hear(&call)?;
        if let Ok(Ok(Stands::InLine(stay))) = &stands {
            let mut in_line = self.in_line.lock().expect("a free lock");
            in_line.push(came_in(*stay, &asked));
        }
        match (self.fault, stands) {
            (Fault::LetsTwoInAtOnce, Ok(Ok(Stands::InsideAlready(_)))) if !was_inside => {
                Ok(Ok(Stands::In(EnrolmentId(CountedIds::nth(9)))))
            }
            (Fault::TakesAnyKeyTwice, Err(mistake)) if mistake.code == "key_in_use" => {
                asked.key = format!("{}:{}", asked.key, asked.contact);
                self.inner.enrol(&call, transaction, asked).await
            }
            (Fault::LetsInTwice, Ok(Ok(Stands::InsideAlready(_)))) => {
                Ok(Ok(Stands::In(EnrolmentId(CountedIds::nth(9)))))
            }
            (Fault::SaysTheyAreNew, Ok(Ok(Stands::InsideAlready(id))))
            | (Fault::HidesTheLine, Ok(Ok(Stands::InLine(id)))) => Ok(Ok(Stands::In(id))),
            (_, stands) => stands,
        }
    }

    async fn leave(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: Leave,
    ) -> Answer<Result<Left, Problem>> {
        let mut call = call.clone();
        let off = self.off.lock().expect("a free lock").clone();
        match self.fault {
            Fault::LeavesFromAnotherProject => asked.project = FIRST,
            Fault::LeavesFromAnotherWorkspace => call = Self::first_workspace(),
            Fault::LeavesEveryAutomation => asked.from = LeaveFrom::Everything,
            Fault::LeavesEveryAudience if matches!(asked.from, LeaveFrom::Audience(_)) => {
                asked.from = LeaveFrom::Everything;
            }
            Fault::LeavesNoAudience if matches!(asked.from, LeaveFrom::Audience(_)) => {
                return Ok(Ok(Left::default()));
            }
            Fault::KeepsWhoLeft => return self.everywhere(&call, &asked).await,
            Fault::LetsNobodyOutWhileOff if off.iter().any(|one| is_of(asked.from, *one)) => {
                return Ok(Ok(Left::default()));
            }
            _ => {}
        }
        let was_inside = match self.fault {
            Fault::EndsTwiceAtOnce => self.is_somewhere(&call, asked.contact).await?,
            _ => false,
        };
        let left = self.inner.leave(&call, transaction, asked).await?;
        self.somebody_left.store(true, Ordering::SeqCst);
        self.hear(&call)?;
        Ok(left.map(|left| match self.fault {
            Fault::LeavesOne => Left {
                ended: left.ended.min(1),
                ..left
            },
            Fault::EndsTwiceAtOnce if was_inside => Left {
                ended: left.ended.max(1),
                ..left
            },
            Fault::CountsWhatIsGone => Left {
                taken_back: left.taken_back + left.handed_over,
                ..left
            },
            _ => left,
        }))
    }
}

fn came_in(stay: EnrolmentId, asked: &Enrol) -> Told {
    Told::Started(EnrolmentStarted {
        enrolment_id: stay,
        automation_id: asked.automation,
        version: 1,
        project_id: asked.project,
        contact_id: asked.contact,
    })
}

fn by_hand(told: Told) -> Told {
    match told {
        Told::Started(_) => told,
        Told::Left(left) => Told::Left(EnrolmentLeft {
            code: "by-hand".to_owned(),
            ..left
        }),
    }
}

fn is_of(from: LeaveFrom, automation: AutomationId) -> bool {
    from == LeaveFrom::Automation(automation)
}

struct FakeBench {
    inner: Arc<Automations>,
    made: AtomicU64,
}

impl FakeBench {
    fn with(fault: Fault) -> Self {
        let automations = Automations {
            inner: FakeAutomations::default(),
            fault,
            made: Mutex::default(),
            off: Mutex::default(),
            most_mails: Mutex::default(),
            somebody_left: AtomicBool::default(),
            ever_told: Mutex::default(),
            in_line: Mutex::default(),
            old_ids: Mutex::default(),
        };
        Self {
            inner: Arc::new(automations),
            made: AtomicU64::new(0),
        }
    }

    fn next(&self) -> uuid::Uuid {
        CountedIds::nth(self.made.fetch_add(1, Ordering::SeqCst) + 1)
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

#[async_trait]
impl Bench for FakeBench {
    fn enrol(&self) -> Arc<dyn AutomationEnrol> {
        self.inner.clone()
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        ProjectId(self.next())
    }

    async fn add_person(&self, workspace: &Workspace, project: ProjectId) -> ContactId {
        let contact = ContactId(self.next());
        self.inner.inner.know(workspace.id, project, contact);
        contact
    }

    async fn add_automation(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        mut made_up: MadeUp,
    ) -> AutomationId {
        match self.inner.fault {
            Fault::LetsEverybodyBack => made_up.again = true,
            Fault::LetsNobodyBack => made_up.again = false,
            _ => {}
        }
        let automation = self.inner.inner.add(workspace.id, project, made_up);
        self.inner
            .made
            .lock()
            .expect("a free lock")
            .push(automation);
        automation
    }

    async fn merge(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        goes: ContactId,
        stays: ContactId,
    ) {
        self.inner.old_ids.lock().expect("a free lock").push(goes);
        let fake = &self.inner.inner;
        let left = fake
            .told(workspace.id)
            .into_iter()
            .find_map(|told| match told {
                Told::Left(left) if [goes, stays].contains(&left.contact_id) => Some(left),
                _ => None,
            });
        let is_inside = |contact| {
            let mut all = self
                .inner
                .made
                .lock()
                .expect("a free lock")
                .clone()
                .into_iter();
            all.any(|automation| fake.inside(automation).contains(&contact))
        };
        let are_inside = is_inside(goes) && is_inside(stays);
        match self.inner.fault {
            Fault::KeepsTwoStaysOfOne => return,
            Fault::MergesOnlyWhoIsInside if !are_inside => return,
            _ => fake.merge(workspace.id, project, goes, stays),
        }
        if self.inner.fault == Fault::EndsBothForAnyReason && left.is_some() {
            let asked = Leave {
                project,
                contact: stays,
                from: LeaveFrom::Everything,
                reason: LeaveReason::Answered,
                actor: Actor::LocalOwner,
            };
            let own = FakeTransaction::begin();
            let ended = fake.leave(&call_in(workspace), &own, asked).await;
            ended.expect("an answer").expect("they may go");
            own.keep();
        }
    }

    async fn finish(&self, _: &Workspace, stay: EnrolmentId) {
        self.inner.inner.finish(stay);
    }

    async fn add_mail(&self, _: &Workspace, stay: EnrolmentId, stands: MailStands) {
        if self.inner.fault != Fault::ForgetsWhatIsUnderWay || stands == MailStands::Waits {
            self.inner.inner.add_mail(stay, stands);
        }
    }

    async fn told(&self, workspace: &Workspace) -> Vec<Told> {
        let told = self.inner.inner.told(workspace.id);
        match self.inner.fault {
            Fault::TellsNobody => Vec::new(),
            Fault::TellsTheWrongReason => told.into_iter().map(by_hand).collect(),
            Fault::TellsWhatWasUndone => self.inner.ever_told.lock().expect("a free lock").clone(),
            Fault::TellsOfTheLine => {
                let in_line = self.inner.in_line.lock().expect("a free lock").clone();
                told.into_iter().chain(in_line).collect()
            }
            _ => told,
        }
    }

    async fn waiting_mails(&self, workspace: &Workspace, contact: ContactId) -> usize {
        let has_left = self.inner.somebody_left.load(Ordering::SeqCst);
        let waiting = self.inner.inner.waiting_mails(workspace.id, contact);
        let mut most = self.inner.most_mails.lock().expect("a free lock");
        let most = most.entry(contact).or_default();
        *most = waiting.max(*most);
        match self.inner.fault {
            Fault::LeavesTheMails => *most,
            Fault::TakesMailsBackAtOnce if has_left => 0,
            _ => waiting,
        }
    }

    async fn switch_off(&self, _: &Workspace, automation: AutomationId) {
        self.inner.off.lock().expect("a free lock").push(automation);
        if self.inner.fault != Fault::LetsInWhileOff {
            self.inner.inner.switch(automation, false);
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
                let case = tokio::spawn(async move { conformance::$case(&bench).await });
                if case.await.is_err() {
                    failed.push(stringify!($case));
                }
            )+
            failed
        }};
    }
    run!(
        entering,
        undoing,
        waiting_in_line,
        leaving,
        leaving_an_audience,
        taking_mails_back,
        telling,
        two_at_once,
        merging,
        merging_who_left,
        merging_what_is_sent,
        coming_back,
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
    let table = [
        (Fault::LetsInTwice, "entering"),
        (Fault::SaysTheyAreNew, "entering"),
        (Fault::TakesAnyKeyTwice, "entering"),
        (Fault::KeepsWhoCameIn, "undoing"),
        (Fault::KeepsWhoLeft, "undoing"),
        (Fault::HidesTheLine, "waiting_in_line"),
        (Fault::LeavesEveryAutomation, "leaving"),
        (Fault::LeavesOne, "leaving"),
        (Fault::LeavesEveryAudience, "leaving_an_audience"),
        (Fault::LeavesNoAudience, "leaving_an_audience"),
        (Fault::LeavesTheMails, "taking_mails_back"),
        (Fault::TakesMailsBackAtOnce, "taking_mails_back"),
        (Fault::CountsWhatIsGone, "taking_mails_back"),
        (Fault::TellsNobody, "telling"),
        (Fault::TellsTheWrongReason, "telling"),
        (Fault::TellsWhatWasUndone, "telling"),
        (Fault::TellsOfTheLine, "telling"),
        (Fault::LetsTwoInAtOnce, "two_at_once"),
        (Fault::EndsTwiceAtOnce, "two_at_once"),
        (Fault::KeepsTwoStaysOfOne, "merging"),
        (Fault::KeepsTwoStaysOfOne, "merging_who_left"),
        (Fault::KeepsTwoStaysOfOne, "merging_what_is_sent"),
        (Fault::MergesOnlyWhoIsInside, "merging_who_left"),
        (Fault::EndsBothForAnyReason, "merging_who_left"),
        (Fault::ForgetsWhatIsUnderWay, "merging_what_is_sent"),
        (Fault::ForgetsTheOldId, "merging"),
        (Fault::LetsEverybodyBack, "coming_back"),
        (Fault::LetsNobodyBack, "coming_back"),
        (Fault::LetsNobodyBack, "merging_who_left"),
        (Fault::EnrolsFromAnotherProject, "keeping_apart"),
        (Fault::EnrolsFromAnotherWorkspace, "keeping_apart"),
        (Fault::LeavesFromAnotherProject, "keeping_apart"),
        (Fault::LeavesFromAnotherWorkspace, "keeping_apart"),
        (Fault::LetsStrangersIn, "refusing"),
        (Fault::LetsStrangersIn, "keeping_apart"),
        (Fault::LetsInWhileOff, "refusing"),
        (Fault::LetsNobodyOutWhileOff, "refusing"),
        (Fault::TakesAnyLength, "refusing"),
    ];
    for (fault, case) in table {
        let failed = failed(fault).await;
        assert!(
            failed.contains(&case),
            "{fault:?} fails {failed:?}, not {case}"
        );
    }
}
