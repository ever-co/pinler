// SPDX-License-Identifier: Apache-2.0
//! The fake walks the seven steps as the suite asks, and the suite notices each fault planted into it.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::name::DeclName;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_delivery_api::testing::conformance;
use ever_pinler_delivery_api::testing::sending::{self, Bench};
use ever_pinler_delivery_api::testing::{FakeDelivery, ServiceDoes, TakenMail, finished};
use ever_pinler_delivery_api::{
    AddEntry, AddedEntry, AfterLostAnswer, AskBlocks, AskBlocksHere, AskClients, AskComing,
    AskGoodHours, AskMay, AskReady, Changed, Clients, ComingDay, DeliverySend, DeliverySenders,
    DeliverySuppression, FindMessages, FoundMail, GoodHour, GoodHours, GroupId, ImportEntries,
    ImportedEntries, LiftEntry, LiftedEntry, ListSenders, MayWrite, Measures, MessageStanding,
    MessageState, MessagesOf, NewMessage, NoteReport, PauseMessages, PauseReason, Purpose,
    QueueMessages, Queued, ReadMessages, Readiness, Sender, SenderFace, SenderId, SenderState,
    SentMessageId, ServiceReason, SignedUpAgain, Standing, StillWanted, StopMessages, To,
    WhichMail,
};
use ever_pinler_mail_api::MessageId;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{
    CountedIds, FakeTransaction, TEST_NOW, Transactions, call_in, two_workspaces,
};
use time::{Duration, OffsetDateTime};

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    CallsAllServiceMail,
    ForgetsTheCountry,
    ForgetsTheHosts,
    TrustsEveryProof,
    OverlooksWhoItIsAbout,
    OverlooksItsProject,
    WritesToTheErased,
    LeavesTheErasedAlone,
    LeavesHolesInItsWords,
    SaysNothing,
    TakesAKeyTwice,
    ForgivesAnotherText,
    ForgivesNoSender,
    ForgivesNoApproval,
    ForgivesNoFooter,
    ForgivesAThirdLetter,
    ForgivesNoRoom,
    KeepsTheGoodOnes,
    KeepsWhatIsUndone,
    SaysAllAreNew,
    SendsAtOnce,
    CountsNoDay,
    ForgetsWhatItRemindsOf,
    AsksNobody,
    TakesSilenceForYes,
    ForgetsTheGroup,
    HoldsNoGroup,
    NeverLetsGo,
    StopsNothing,
    PausesNothing,
    CountsNobody,
    SendsAllAgain,
    SendsNothingAgain,
    SendsWhatWasInHand,
    LeavesItInHand,
    TellsNobodyThatItBounced,
    ChangesTheNumber,
    ForgetsTheStart,
    ForgetsTheEnd,
    MixesWorkspaces,
    MixesProjects,
    FindsNothing,
    LeavesOutWhatIsNotFound,
    KnowsNoIds,
    FindsWhatWaits,
    ShowsTheirOwnLink,
    ForgetsAnAnswerTooSoon,
    NeverSaysItIsNotOurs,
    LetsOthersWait,
    BlocksForEveryReport,
    ForgetsForGood,
    SaysNoWithoutAReason,
    MixesTheOrder,
    CallsEverybodyACustomer,
    ForgetsTheAudience,
    WritesBeforeItIsProven,
    ForgivesAnotherFooter,
    IsAlwaysReady,
    ForgetsWhatItSent,
    ForgetsWhatWaits,
    LeavesOutToday,
    LooksOneDayAhead,
    PromisesInAPause,
    CountsInItsOwnZone,
    MeasuresEverything,
    OffersAnHourTooSoon,
    MixesTheSenders,
    LooksInEveryProject,
    CountsForEver,
}

/// Says when the person asked for a service mail, or that they did not.
const fn set_asked(message: &mut NewMessage, time: Option<OffsetDateTime>) {
    if let Purpose::Service { asked_at, .. } = &mut message.purpose {
        *asked_at = time;
    }
}

/// The code of a refusal that a fault leaves out.
fn forgiven(fault: Fault) -> Option<&'static str> {
    match fault {
        Fault::ForgivesAnotherText => Some("key_in_use"),
        Fault::ForgivesNoSender => Some("not_found"),
        Fault::ForgivesNoApproval => Some("not_approved"),
        Fault::ForgivesNoFooter => Some("footer_missing"),
        Fault::ForgivesAThirdLetter => Some("reminded_already"),
        Fault::ForgivesNoRoom => Some("too_many_waiting"),
        _ => None,
    }
}

/// What the bench remembers of the messages it saw.
#[derive(Debug, Default)]
struct Seen {
    groups: HashSet<(ProjectId, GroupId)>,
    projects: HashMap<SentMessageId, ProjectId>,
    /// Whether the sender dies over the next mail.
    dies: bool,
    /// The project of each sender.
    of_senders: HashMap<SenderId, ProjectId>,
    /// The first sender whose people clicked.
    reacted: Option<SenderId>,
}

#[derive(Clone)]
struct Delivery {
    inner: FakeDelivery,
    fault: Fault,
    seen: Arc<Mutex<Seen>>,
    count: Arc<AtomicU64>,
}

impl Delivery {
    fn has(&self, fault: Fault) -> bool {
        self.fault == fault
    }

    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn call(&self, call: &Call) -> Call {
        if self.has(Fault::MixesWorkspaces) {
            return call_in(&two_workspaces()[0]);
        }
        call.clone()
    }

    fn spoil(&self, message: &mut NewMessage) {
        if let Some(group) = message.group {
            self.seen().groups.insert((message.project, group));
        }
        match self.fault {
            Fault::CallsAllServiceMail => {
                message.purpose = Purpose::Service {
                    reason: ServiceReason::ConfirmSignUp,
                    asked_at: None,
                };
            }
            Fault::TakesAKeyTwice => {
                let count = self.count.fetch_add(1, Ordering::SeqCst);
                message.key = format!("{}:{count}", message.key);
            }
            Fault::OverlooksWhoItIsAbout => {
                if let Some(about) = message.purpose.proof_is_for() {
                    message.to = To::Contact(about.contact);
                }
            }
            Fault::OverlooksItsProject => {
                if let Some(about) = message.purpose.proof_is_for() {
                    message.project = about.project;
                }
            }
            Fault::ForgivesAnotherFooter if message.purpose.kind() == PurposeKind::Service => {
                if matches!(message.to, To::Contact(_)) {
                    message.message = finished(PurposeKind::Service, "Another footer");
                }
            }
            Fault::WritesToTheErased => set_asked(message, Some(TEST_NOW)),
            Fault::LeavesTheErasedAlone => set_asked(message, None),
            Fault::ForgetsWhatItRemindsOf => message.reminds_of = None,
            Fault::AsksNobody => message.owner = None,
            Fault::ForgetsTheGroup => message.group = None,
            Fault::SendsAllAgain => message.after_lost_answer = AfterLostAnswer::SendAgain,
            Fault::SendsNothingAgain => message.after_lost_answer = AfterLostAnswer::Leave,
            Fault::SendsWhatWasInHand if self.seen().dies => {
                message.after_lost_answer = AfterLostAnswer::SendAgain;
            }
            Fault::ForgetsTheStart => message.not_before = None,
            Fault::ForgetsTheEnd => message.not_after = None,
            _ => {}
        }
    }

    async fn queue_one_by_one(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: QueueMessages,
    ) -> Answer<Result<Vec<Queued>, Problem>> {
        let mut queued = Vec::new();
        for message in asked.messages {
            let messages = vec![message];
            let one = QueueMessages { messages };
            match self.inner.queue(call, transaction, one).await? {
                Ok(one) => queued.extend(one),
                Err(refused) => return Ok(Err(refused)),
            }
        }
        Ok(Ok(queued))
    }

    fn spoil_words(&self, mut standing: MessageStanding) -> MessageStanding {
        match self.fault {
            Fault::SaysNothing => standing.sentence = None,
            Fault::LeavesItInHand
                if self.seen().dies && standing.state == MessageState::Unknown =>
            {
                (standing.state, standing.why) = (MessageState::Sending, None);
            }
            Fault::LeavesHolesInItsWords if standing.why.is_some() => {
                standing.sentence = Some("This waits for {sender}.".to_owned());
            }
            _ => {}
        }
        standing
    }

    fn spoil_found(&self, call: &Call, which: &WhichMail, found: &mut FoundMail) {
        let is_an_id = matches!(which, WhichMail::Message(_));
        let is_at_home = call.workspace == call_in(&two_workspaces()[0]).workspace;
        match (self.fault, &mut *found) {
            (Fault::KnowsNoIds, _) if is_an_id => *found = FoundMail::NotOurs,
            (Fault::ForgetsAnAnswerTooSoon, FoundMail::NotKnownYet) => {
                *found = FoundMail::NotOurs;
            }
            (Fault::NeverSaysItIsNotOurs, FoundMail::NotOurs) if !is_an_id => {
                *found = FoundMail::NotKnownYet;
            }
            (Fault::LetsOthersWait, FoundMail::NotOurs) if !is_an_id && !is_at_home => {
                *found = FoundMail::NotKnownYet;
            }
            (Fault::ShowsTheirOwnLink, FoundMail::Ours(one)) => {
                let link = "https://app.example.com/confirm?token=made-up";
                one.text = Some(link.to_owned());
            }
            _ => {}
        }
    }

    fn spoil_answer(&self, answer: MayWrite) -> MayWrite {
        match (self.fault, answer) {
            (Fault::SaysNoWithoutAReason, MayWrite::DoNotWrite(_)) => {
                MayWrite::DoNotWrite(Vec::new())
            }
            (Fault::CallsEverybodyACustomer, MayWrite::OneLetter(proof)) => {
                MayWrite::Customer(proof)
            }
            (_, answer) => answer,
        }
    }
}

#[async_trait]
impl DeliverySend for Delivery {
    async fn queue(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: QueueMessages,
    ) -> Answer<Result<Vec<Queued>, Problem>> {
        for message in &mut asked.messages {
            self.spoil(message);
        }
        let projects: Vec<ProjectId> = asked.messages.iter().map(|one| one.project).collect();
        let own = FakeTransaction::begin();
        let queued = match self.fault {
            Fault::KeepsTheGoodOnes => self.queue_one_by_one(call, transaction, asked).await?,
            Fault::KeepsWhatIsUndone => self.inner.queue(call, &own, asked).await?,
            _ => self.inner.queue(call, transaction, asked).await?,
        };
        own.keep();
        let mut queued = match queued {
            Err(refused) if forgiven(self.fault) == Some(refused.code.as_ref()) => Vec::new(),
            Err(refused) => return Ok(Err(refused)),
            Ok(queued) => queued,
        };
        for (one, project) in queued.iter_mut().zip(projects) {
            self.seen().projects.insert(one.standing.id, project);
            one.was_there &= !self.has(Fault::SaysAllAreNew);
            if self.has(Fault::TellsNobodyThatItBounced) {
                (one.standing.why, one.standing.sentence) = (None, None);
            }
        }
        if self.has(Fault::SendsAtOnce) {
            self.inner.work(TEST_NOW);
        }
        Ok(Ok(queued))
    }

    async fn may(&self, call: &Call, mut asked: AskMay) -> Answer<Vec<MayWrite>> {
        match self.fault {
            Fault::MixesTheOrder => asked.contacts.reverse(),
            Fault::ForgetsTheAudience => asked.audience = None,
            _ => {}
        }
        let answers = self.inner.may(&self.call(call), asked).await?;
        Ok(answers
            .into_iter()
            .map(|answer| self.spoil_answer(answer))
            .collect())
    }

    async fn read(&self, call: &Call, mut asked: ReadMessages) -> Answer<Vec<MessageStanding>> {
        if self.has(Fault::MixesProjects) {
            let first = asked.messages.first();
            let project = first.and_then(|id| self.seen().projects.get(id).copied());
            asked.project = project.unwrap_or(asked.project);
        }
        let read = self.inner.read(&self.call(call), asked).await?;
        Ok(read
            .into_iter()
            .map(|standing| self.spoil_words(standing))
            .collect())
    }

    async fn stop(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: StopMessages,
    ) -> Answer<Changed> {
        if self.has(Fault::StopsNothing) {
            return Ok(Changed { messages: 0 });
        }
        self.inner.stop(&self.call(call), transaction, asked).await
    }

    async fn hold(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: PauseMessages,
    ) -> Answer<Changed> {
        if self.has(Fault::PausesNothing) {
            return Ok(Changed { messages: 0 });
        }
        self.inner.hold(call, transaction, asked).await
    }

    async fn release(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: PauseMessages,
    ) -> Answer<Changed> {
        if self.has(Fault::NeverLetsGo) {
            return Ok(Changed { messages: 0 });
        }
        self.inner.release(call, transaction, asked).await
    }

    async fn find(&self, call: &Call, asked: FindMessages) -> Answer<Vec<FoundMail>> {
        let mails = asked.mails.clone();
        let mut found = self.inner.find(&self.call(call), asked).await?;
        match self.fault {
            Fault::FindsNothing => found.fill(FoundMail::NotOurs),
            Fault::LeavesOutWhatIsNotFound => {
                found.retain(|one| matches!(one, FoundMail::Ours(_)));
            }
            _ => {}
        }
        let mut ours = found.iter().filter(|one| matches!(one, FoundMail::Ours(_)));
        let another = ours.next().cloned();
        for (which, one) in mails.iter().zip(&mut found) {
            if let (WhichMail::Message(id), Some(another)) = (which, &another)
                && self.has(Fault::FindsWhatWaits)
                && self.seen().projects.contains_key(id)
            {
                *one = another.clone();
            }
            self.spoil_found(call, which, one);
        }
        Ok(found)
    }

    async fn note_report(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut report: NoteReport,
    ) -> Answer<Nothing> {
        match self.fault {
            Fault::BlocksForEveryReport => report.for_good = true,
            Fault::ForgetsForGood => report.for_good = false,
            _ => {}
        }
        self.inner.note_report(call, transaction, report).await
    }
}

#[async_trait]
impl DeliverySenders for Delivery {
    async fn list(&self, call: &Call, asked: ListSenders) -> Answer<Vec<Sender>> {
        let mut senders = self.inner.list(call, asked).await?;
        if self.has(Fault::MixesTheOrder) {
            senders.reverse();
        }
        for sender in &mut senders {
            match self.fault {
                Fault::CountsInItsOwnZone => "UTC".clone_into(&mut sender.time_zone),
                Fault::MeasuresEverything => {
                    sender.measures = Measures {
                        reports: true,
                        clicks: true,
                    };
                }
                _ => {}
            }
        }
        Ok(senders)
    }

    async fn ready(&self, call: &Call, asked: AskReady) -> Answer<Result<Readiness, Problem>> {
        let mut ready = self.inner.ready(call, asked).await?;
        if let Ok(ready) = &mut ready {
            match self.fault {
                Fault::IsAlwaysReady => ready.lacks.clear(),
                Fault::ForgetsWhatItSent => ready.sent_today = 0,
                _ => {}
            }
        }
        Ok(ready)
    }

    async fn coming(
        &self,
        call: &Call,
        asked: AskComing,
    ) -> Answer<Result<Vec<ComingDay>, Problem>> {
        let ready = AskReady {
            project: asked.project,
            sender: asked.sender,
            purpose: asked.purpose,
        };
        let ready = self.inner.ready(call, ready).await?;
        let mut coming = self.inner.coming(call, asked).await?;
        let (Ok(ready), Ok(days)) = (ready, &mut coming) else {
            return Ok(coming);
        };
        let today = ComingDay {
            on: TEST_NOW.date(),
            places: ready.most_a_day - ready.sent_today,
        };
        match self.fault {
            Fault::ForgetsWhatWaits if !days.is_empty() => days[0] = today,
            Fault::LeavesOutToday if !days.is_empty() => {
                days.remove(0);
            }
            Fault::LooksOneDayAhead => days.truncate(1),
            Fault::PromisesInAPause if days.is_empty() => days.push(today),
            _ => {}
        }
        Ok(coming)
    }

    async fn good_hours(
        &self,
        call: &Call,
        mut asked: AskGoodHours,
    ) -> Answer<Result<GoodHours, Problem>> {
        if self.has(Fault::LooksInEveryProject) {
            let own = self.seen().of_senders.get(&asked.sender).copied();
            asked.project = own.unwrap_or(asked.project);
        }
        let mut hours = self.inner.good_hours(call, asked).await?;
        if let (Ok(hours), true) = (&mut hours, self.has(Fault::OffersAnHourTooSoon)) {
            hours.best = hours.best.or(Some(GoodHour {
                weekday: 2,
                from: 9,
                until: 11,
                reactions: hours.reactions,
            }));
        }
        Ok(hours)
    }
}

/// The list, for a bench whose list counts nobody it stopped.
struct List(Delivery);

#[async_trait]
impl DeliverySuppression for List {
    async fn ask(&self, call: &Call, asked: AskBlocks) -> Answer<Vec<Standing>> {
        self.0.inner.ask(call, asked).await
    }

    async fn ask_here(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: AskBlocksHere,
    ) -> Answer<Standing> {
        self.0.inner.ask_here(call, transaction, asked).await
    }

    async fn add(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        entry: AddEntry,
    ) -> Answer<Result<AddedEntry, Problem>> {
        let mut added = self.0.inner.add(call, transaction, entry).await?;
        if let (Ok(added), true) = (&mut added, self.0.has(Fault::CountsNobody)) {
            added.stopped = 0;
        }
        Ok(added)
    }

    async fn import(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        list: ImportEntries,
    ) -> Answer<Result<ImportedEntries, Problem>> {
        self.0.inner.import(call, transaction, list).await
    }

    async fn lift(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        entry: LiftEntry,
    ) -> Answer<Result<Option<LiftedEntry>, Problem>> {
        self.0.inner.lift(call, transaction, entry).await
    }

    async fn signed_up_again(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: SignedUpAgain,
    ) -> Answer<Result<Vec<LiftedEntry>, Problem>> {
        self.0.inner.signed_up_again(call, transaction, asked).await
    }

    async fn clients(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: AskClients,
    ) -> Answer<Clients> {
        self.0.inner.clients(call, transaction, asked).await
    }
}

struct FakeBench(Delivery);

impl FakeBench {
    fn with(fault: Fault) -> Self {
        Self(Delivery {
            inner: FakeDelivery::default(),
            fault,
            seen: Arc::default(),
            count: Arc::default(),
        })
    }

    const fn fake(&self) -> &FakeDelivery {
        &self.0.inner
    }

    /// Lets every group go on, as if nobody had to look at one that is held.
    async fn release_groups(&self) {
        let groups: Vec<_> = self.0.seen().groups.iter().copied().collect();
        for (project, group) in groups {
            let asked = PauseMessages {
                project,
                which: MessagesOf::Group(group),
                actor: Actor::LocalOwner,
            };
            let transaction = FakeTransaction::begin();
            let call = call_in(&two_workspaces()[0]);
            let released = self.fake().release(&call, &transaction, asked).await;
            assert!(released.is_ok());
            transaction.keep();
        }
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
impl conformance::Bench for FakeBench {
    fn suppression(&self) -> Arc<dyn DeliverySuppression> {
        Arc::new(List(self.0.clone()))
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        let count = self.0.count.fetch_add(1, Ordering::SeqCst);
        ProjectId(CountedIds::nth(0x9A0_0000 + count))
    }

    async fn add_person(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        addresses: &[&str],
    ) -> Vec<ContactId> {
        self.fake().add_person(workspace.id, project, addresses)
    }

    async fn add_example(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        address: &str,
    ) -> ContactId {
        self.fake().add_example(workspace.id, project, address)
    }

    async fn separate_clients(&self, workspace: &Workspace, on: bool) {
        self.fake().separate_clients(workspace.id, on);
    }

    async fn leave_out_shared(&self, _: &Workspace, project: ProjectId) {
        self.fake().leave_out_shared(project, true);
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn send(&self) -> Arc<dyn DeliverySend> {
        Arc::new(self.0.clone())
    }

    fn senders(&self) -> Arc<dyn DeliverySenders> {
        Arc::new(self.0.clone())
    }

    async fn add_sender(&self, workspace: &Workspace, project: ProjectId, name: &str) -> Sender {
        let sender = self.fake().add_sender(workspace.id, project, name);
        self.0.seen().of_senders.insert(sender.id, project);
        sender
    }

    async fn change_sender(&self, id: SenderId, face: SenderFace) {
        self.fake().change_sender(id, |own| *own = face);
    }

    async fn set_sender(&self, id: SenderId, state: SenderState, paused: Option<PauseReason>) {
        let is_early = self.0.has(Fault::WritesBeforeItIsProven);
        let state = if is_early && state == SenderState::Testing {
            SenderState::Open
        } else {
            state
        };
        self.fake().set_sender(id, state, paused);
    }

    async fn count_in(&self, id: SenderId, time_zone: &str, measures: Measures) {
        self.fake().count_in(id, time_zone, measures);
    }

    async fn react(&self, id: SenderId, at: OffsetDateTime, count: u32) {
        let first = *self.0.seen().reacted.get_or_insert(id);
        let id = if self.0.has(Fault::MixesTheSenders) {
            first
        } else {
            id
        };
        let at = if self.0.has(Fault::CountsForEver) {
            at.max(TEST_NOW - Duration::DAY)
        } else {
            at
        };
        self.fake().react(id, at, count);
    }

    async fn stand_by(&self, purpose: &Purpose) {
        self.fake().stand_by(purpose);
    }

    async fn end_proofs(&self, contact: ContactId) {
        if !self.0.has(Fault::TrustsEveryProof) {
            self.fake().end_proofs(contact);
        }
    }

    async fn ask_consent_first(&self, contact: ContactId, asks: bool) {
        let asks = asks && !self.0.has(Fault::ForgetsTheCountry);
        self.fake().ask_consent_first(contact, asks);
    }

    async fn came_from_a_host(&self, contact: ContactId, did: bool) {
        let did = did && !self.0.has(Fault::ForgetsTheHosts);
        self.fake().came_from_a_host(contact, did);
    }

    async fn confirm_address(&self, actor: Actor, address: &str) {
        self.fake().confirm_address(actor, address);
    }

    async fn owner_says(&self, name: DeclName, answer: Option<StillWanted>) {
        let answer = if self.0.has(Fault::TakesSilenceForYes) {
            answer.or(Some(StillWanted::Yes))
        } else {
            answer
        };
        self.fake().owner_says(name, answer);
    }

    async fn service_does(&self, does: ServiceDoes) {
        self.0.seen().dies = does == ServiceDoes::OutlivesTheSender;
        self.fake().service_does(does);
    }

    async fn let_wait(&self, most: usize) {
        self.fake().let_wait(most);
    }

    async fn work(&self, now: OffsetDateTime) {
        self.fake().work(now);
        if self.0.has(Fault::CountsNoDay) {
            self.fake().work(now + Duration::DAY);
        }
        if self.0.has(Fault::HoldsNoGroup) {
            self.release_groups().await;
            self.fake().work(now);
        }
    }

    async fn taken(&self) -> Vec<TakenMail> {
        let mut taken = self.fake().taken();
        if let (Some(last), true) = (taken.last_mut(), self.0.has(Fault::ChangesTheNumber))
            && let Ok(another) = MessageId::new("another", "mail.example.com")
        {
            last.number = another;
        }
        taken
    }
}

/// Runs every case with this fault, and answers the names of those that failed.
async fn failed(fault: Fault) -> Vec<&'static str> {
    macro_rules! run {
        ($($case:ident),+ $(,)?) => {{
            let mut failed = Vec::new();
            $(
                let bench = FakeBench::with(fault);
                let case = tokio::spawn(async move { sending::$case(&bench).await });
                if case.await.is_err() {
                    failed.push(stringify!($case));
                }
            )+
            failed
        }};
    }
    run!(
        table,
        order,
        keys,
        approval,
        proof_of_another,
        letters,
        reminders,
        owners,
        groups,
        stopping,
        blocked_while_it_waits,
        erased,
        lost_answers,
        dead_with_a_mail_in_hand,
        times,
        finding,
        a_number_that_is_not_known_yet,
        coming_back,
        may,
        test_to_myself,
        test_of_a_newsletter,
        senders,
        what_a_sender_measures,
        good_hours,
        coming,
        apart,
    )
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(failed(Fault::None).await, [] as [&str; 0]);
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let table = [
        (Fault::CallsAllServiceMail, "table"),
        (Fault::ForgetsTheCountry, "table"),
        (Fault::ForgetsTheHosts, "table"),
        (Fault::TrustsEveryProof, "table"),
        (Fault::LeavesHolesInItsWords, "order"),
        (Fault::SaysNothing, "order"),
        (Fault::TakesAKeyTwice, "keys"),
        (Fault::ForgivesAnotherText, "keys"),
        (Fault::ForgivesNoSender, "keys"),
        (Fault::KeepsTheGoodOnes, "keys"),
        (Fault::KeepsWhatIsUndone, "keys"),
        (Fault::SaysAllAreNew, "keys"),
        (Fault::ForgivesNoApproval, "approval"),
        (Fault::ForgivesNoFooter, "approval"),
        (Fault::SendsAtOnce, "approval"),
        (Fault::OverlooksWhoItIsAbout, "proof_of_another"),
        (Fault::OverlooksItsProject, "proof_of_another"),
        (Fault::CountsNoDay, "letters"),
        (Fault::ForgivesAThirdLetter, "reminders"),
        (Fault::ForgetsWhatItRemindsOf, "reminders"),
        (Fault::AsksNobody, "owners"),
        (Fault::TakesSilenceForYes, "owners"),
        (Fault::ForgetsTheGroup, "groups"),
        (Fault::HoldsNoGroup, "groups"),
        (Fault::NeverLetsGo, "groups"),
        (Fault::StopsNothing, "stopping"),
        (Fault::PausesNothing, "stopping"),
        (Fault::CountsNobody, "blocked_while_it_waits"),
        (Fault::WritesToTheErased, "erased"),
        (Fault::LeavesTheErasedAlone, "erased"),
        (Fault::SendsAllAgain, "lost_answers"),
        (Fault::SendsNothingAgain, "lost_answers"),
        (Fault::ChangesTheNumber, "lost_answers"),
        (Fault::SendsWhatWasInHand, "dead_with_a_mail_in_hand"),
        (Fault::LeavesItInHand, "dead_with_a_mail_in_hand"),
        (Fault::TellsNobodyThatItBounced, "coming_back"),
        (Fault::ForgetsTheStart, "times"),
        (Fault::ForgetsTheEnd, "times"),
        (Fault::MixesWorkspaces, "finding"),
        (Fault::FindsNothing, "finding"),
        (Fault::LeavesOutWhatIsNotFound, "finding"),
        (Fault::KnowsNoIds, "finding"),
        (Fault::FindsWhatWaits, "finding"),
        (Fault::ShowsTheirOwnLink, "finding"),
        (
            Fault::ForgetsAnAnswerTooSoon,
            "a_number_that_is_not_known_yet",
        ),
        (
            Fault::NeverSaysItIsNotOurs,
            "a_number_that_is_not_known_yet",
        ),
        (Fault::LetsOthersWait, "a_number_that_is_not_known_yet"),
        (Fault::BlocksForEveryReport, "coming_back"),
        (Fault::ForgetsForGood, "coming_back"),
        (Fault::SaysNoWithoutAReason, "may"),
        (Fault::MixesTheOrder, "may"),
        (Fault::CallsEverybodyACustomer, "may"),
        (Fault::ForgetsTheAudience, "may"),
        (Fault::WritesBeforeItIsProven, "test_to_myself"),
        (Fault::ForgivesAnotherFooter, "test_of_a_newsletter"),
        (Fault::MixesTheOrder, "senders"),
        (Fault::IsAlwaysReady, "senders"),
        (Fault::ForgetsWhatItSent, "senders"),
        (Fault::CountsInItsOwnZone, "what_a_sender_measures"),
        (Fault::MeasuresEverything, "what_a_sender_measures"),
        (Fault::OffersAnHourTooSoon, "good_hours"),
        (Fault::MixesTheSenders, "good_hours"),
        (Fault::LooksInEveryProject, "good_hours"),
        (Fault::CountsForEver, "good_hours"),
        (Fault::ForgetsWhatWaits, "coming"),
        (Fault::LeavesOutToday, "coming"),
        (Fault::LooksOneDayAhead, "coming"),
        (Fault::PromisesInAPause, "coming"),
        (Fault::MixesProjects, "apart"),
        (Fault::ForgivesNoRoom, "apart"),
    ];
    let mut unnoticed = Vec::new();
    for (fault, case) in table {
        let failed = failed(fault).await;
        if !failed.contains(&case) {
            unnoticed.push(format!("{fault:?}: {failed:?}, not {case}"));
        }
    }
    assert_eq!(unnoticed, [] as [String; 0]);
}
