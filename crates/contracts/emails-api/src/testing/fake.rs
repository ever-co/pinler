// SPDX-License-Identifier: Apache-2.0
//! `emails` in memory, for whoever sends through it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_approvals_api::Fingerprint;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_delivery_api::{SenderId, SentMessageId, not_approved};
use ever_pinler_templates_api::VersionId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction};
use time::OffsetDateTime;

use crate::{
    AboutEmail, AddPerson, Added, Email, EmailFigures, EmailFinished, EmailId, EmailSends,
    EmailState, Ended, Figure, Halt, LeftOut, NotMeasured, OpenEmail, ReadEmails, StopEmail,
    TakeOut, WhichEmails, WillNotGo, email_not_found, email_stopped, text_not_in_email,
};

/// Where the mail of one person is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Waits,
    Sent,
    DoesNotGo,
}

/// One person in one stay.
#[derive(Debug, Clone)]
struct Line {
    asked: AddPerson,
    answer: Added,
    place: Place,
}

#[derive(Debug, Clone)]
struct Kept {
    workspace: WorkspaceId,
    email: Email,
    sender: SenderId,
    texts: Vec<VersionId>,
    lines: Vec<Line>,
}

#[derive(Debug, Clone, Default)]
struct State {
    emails: Vec<Kept>,
    texts: BTreeMap<VersionId, Fingerprint>,
    senders: BTreeMap<SenderId, Fingerprint>,
    left_out: BTreeMap<ContactId, LeftOut>,
    finished: Vec<EmailFinished>,
    messages: u64,
}

/// The module without a database. It knows the texts and senders a test names, and sends nothing. A copy shares the same
/// e-mails.
#[derive(Debug, Clone, Default)]
pub struct FakeEmails {
    state: Arc<Mutex<State>>,
}

impl FakeEmails {
    /// No e-mail yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A saved version, with the mark a yes has to name.
    pub fn know_text(&self, version: VersionId, mark: Fingerprint) {
        self.state().texts.insert(version, mark);
    }

    /// A sender, with the mark a yes has to name.
    pub fn know_sender(&self, sender: SenderId, mark: Fingerprint) {
        self.state().senders.insert(sender, mark);
    }

    /// From now on this person gets no e-mail, and this is why.
    pub fn leave_out(&self, contact: ContactId, why: LeftOut) {
        self.state().left_out.insert(contact, why);
    }

    /// Lets every mail that waits leave at this time.
    pub fn send(&self, now: OffsetDateTime) {
        for kept in &mut self.state().emails {
            kept.send(now);
        }
    }

    /// Pauses an e-mail, as a person does it on its page.
    pub fn pause(&self, email: EmailId, why: Halt) {
        self.with(email, |kept| {
            kept.email.state = EmailState::Paused;
            kept.email.why = Some(why);
        });
    }

    /// Changes the figures of an e-mail, as clicks and answers do it.
    pub fn measure(&self, email: EmailId, change: impl FnOnce(&mut EmailFigures)) {
        self.with(email, |kept| change(&mut kept.email.figures));
    }

    /// The people whose mail waits or left, in the order they came, each as the caller added them.
    #[must_use]
    pub fn people_of(&self, email: EmailId) -> Vec<AddPerson> {
        let state = self.state();
        let kept = state.emails.iter().find(|kept| kept.email.id == email);
        let lines = kept.into_iter().flat_map(|kept| &kept.lines);
        let going = lines.filter(|line| line.has_a_mail() && line.place != Place::DoesNotGo);
        going.map(|line| line.asked.clone()).collect()
    }

    /// The events that an e-mail is over, the oldest first.
    #[must_use]
    pub fn finished(&self) -> Vec<EmailFinished> {
        self.state().finished.clone()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with(&self, email: EmailId, change: impl FnOnce(&mut Kept)) {
        let mut state = self.state();
        let mut emails = state.emails.iter_mut();
        change(
            emails
                .find(|kept| kept.email.id == email)
                .expect("an e-mail"),
        );
    }

    /// Changes the e-mails, and puts them back when the caller undoes its transaction.
    fn change<T>(&self, transaction: &dyn Transaction, change: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.state();
        let before = state.clone();
        let changed = change(&mut state);
        let shared = Arc::clone(&self.state);
        FakeTransaction::on_undo(transaction, move || {
            *shared.lock().unwrap_or_else(PoisonError::into_inner) = before;
        });
        changed
    }
}

impl Line {
    const fn has_a_mail(&self) -> bool {
        matches!(self.answer, Added::Queued { .. })
    }

    fn is_at(&self, place: Place) -> bool {
        self.has_a_mail() && self.place == place
    }
}

impl Kept {
    fn count(&self, place: Place) -> u32 {
        number(self.lines.iter().filter(|line| line.is_at(place)).count())
    }

    /// The e-mail with its numbers of now.
    fn seen(&self) -> Email {
        let with_mail = self.lines.iter().filter(|line| line.has_a_mail()).count();
        let mut email = self.email.clone();
        email.people = Some(number(with_mail));
        email.left_out = number(self.lines.len() - with_mail);
        email.waiting = self.count(Place::Waits);
        email.figures.sent = self.count(Place::Sent);
        email.figures.not_sent = self.count(Place::DoesNotGo);
        email
    }

    fn send(&mut self, now: OffsetDateTime) {
        if self.email.state != EmailState::Sending || self.count(Place::Waits) == 0 {
            return;
        }
        for line in &mut self.lines {
            if line.is_at(Place::Waits) {
                line.place = Place::Sent;
            }
        }
        if self.email.first_at.is_none() {
            self.email.first_at = Some(now);
            self.email.figures = nobody_measures(self.email.figures);
        }
        self.email.last_at = Some(now);
    }

    /// Takes the mails out that wait and fit, and says how many.
    fn let_go(&mut self, fits: impl Fn(&AddPerson) -> bool) -> WillNotGo {
        let mut mails = 0;
        for line in &mut self.lines {
            if line.is_at(Place::Waits) && fits(&line.asked) {
                line.place = Place::DoesNotGo;
                mails += 1;
            }
        }
        WillNotGo { mails }
    }
}

/// The figures after the first mail in a workspace whose sender measures nothing.
const fn nobody_measures(figures: EmailFigures) -> EmailFigures {
    const NO_REPORTS: Figure = Figure::NotMeasured(NotMeasured::NoReports);
    EmailFigures {
        arrived: NO_REPORTS,
        came_back: NO_REPORTS,
        clicked: Figure::NotMeasured(NotMeasured::CountingOff),
        answered: Figure::NotMeasured(NotMeasured::NobodyReads),
        spam: NO_REPORTS,
        left: Figure::counted(0),
        ..figures
    }
}

fn number(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

impl State {
    fn find(&mut self, workspace: WorkspaceId, email: EmailId) -> Option<&mut Kept> {
        let mut emails = self.emails.iter_mut();
        emails.find(|kept| kept.workspace == workspace && kept.email.id == email)
    }

    fn open(&mut self, workspace: WorkspaceId, open: OpenEmail) -> Result<Email, Problem> {
        let count = self.emails.len() as u64;
        let is_this = |kept: &&mut Kept| {
            let same_project = kept.email.project == open.project;
            kept.workspace == workspace
                && same_project
                && kept.email.record.as_ref() == Some(&open.record)
        };
        if let Some(kept) = self.emails.iter_mut().find(is_this) {
            if kept.email.state.is_over() {
                return Err(email_stopped());
            }
            kept.email.name = open.name;
            kept.sender = open.sender;
            kept.texts = open.texts;
            return Ok(kept.seen());
        }
        let kept = Kept {
            workspace,
            email: Email {
                id: EmailId(CountedIds::nth(0xE3A_1000 + count)),
                project: open.project,
                name: open.name,
                record: Some(open.record),
                state: EmailState::Sending,
                why: None,
                people: None,
                waiting: 0,
                left_out: 0,
                first_at: None,
                last_at: None,
                figures: EmailFigures::nothing_sent(),
            },
            sender: open.sender,
            texts: open.texts,
            lines: Vec::new(),
        };
        let seen = kept.seen();
        self.emails.push(kept);
        Ok(seen)
    }

    fn add(&mut self, workspace: WorkspaceId, add: AddPerson) -> Result<Added, Problem> {
        add.check()?;
        let text = self.texts.get(&add.version).cloned();
        let why = self.left_out.get(&add.contact).cloned();
        let message = SentMessageId(CountedIds::nth(0x3A1_1000 + self.messages));
        let senders = self.senders.clone();
        let kept = self.find(workspace, add.email);
        let kept = kept.filter(|kept| kept.email.project == add.project);
        let kept = kept.ok_or_else(email_not_found)?;
        let is_this =
            |line: &&Line| line.asked.contact == add.contact && line.asked.stay == add.stay;
        if let Some(line) = kept.lines.iter().find(is_this) {
            return Ok(as_before(&line.answer));
        }
        if kept.email.state.is_over() {
            return Err(email_stopped());
        }
        let text = text.filter(|_| kept.texts.contains(&add.version));
        let text = text.ok_or_else(text_not_in_email)?;
        let sender = senders.get(&kept.sender).ok_or_else(not_approved)?;
        add.is_approved(&text, sender)?;
        let answer = match why {
            Some(why) => Added::LeftOut(why),
            None => Added::Queued {
                message,
                was_there: false,
            },
        };
        kept.lines.push(Line {
            asked: add,
            answer: answer.clone(),
            place: Place::Waits,
        });
        self.messages += 1;
        Ok(answer)
    }

    fn stop(&mut self, workspace: WorkspaceId, stop: &StopEmail) -> WillNotGo {
        let kept = self.find(workspace, stop.email);
        let kept = kept.filter(|kept| kept.email.project == stop.project);
        let Some(kept) = kept.filter(|kept| !kept.email.state.is_over()) else {
            return WillNotGo { mails: 0 };
        };
        let will_not_go = kept.let_go(|_| true);
        kept.email.state = EmailState::Stopped;
        kept.email.why = Some(Halt::APerson);
        let seen = kept.seen();
        self.finished.push(EmailFinished {
            about: AboutEmail {
                send_id: seen.id,
                project_id: seen.project,
                record: seen.record,
                round: 1,
            },
            how: Ended::Stopped(Halt::APerson),
            sent: seen.figures.sent,
            not_sent: seen.figures.not_sent,
        });
        will_not_go
    }
}

/// The first answer once more.
fn as_before(answer: &Added) -> Added {
    match answer {
        Added::Queued { message, .. } => Added::Queued {
            message: *message,
            was_there: true,
        },
        Added::LeftOut(why) => Added::LeftOut(why.clone()),
    }
}

#[async_trait]
impl EmailSends for FakeEmails {
    async fn read(&self, call: &Call, ask: ReadEmails) -> Answer<Vec<Email>> {
        let workspace = call.scope()?.workspace();
        ask.check()?;
        let state = self.state();
        let own: Vec<&Kept> = state
            .emails
            .iter()
            .filter(|kept| kept.workspace == workspace && kept.email.project == ask.project)
            .collect();
        let find = |fits: &dyn Fn(&Email) -> bool| own.iter().find(|kept| fits(&kept.email));
        let found = match &ask.which {
            WhichEmails::Ids(ids) => ids
                .iter()
                .filter_map(|id| find(&|email| email.id == *id))
                .map(|kept| kept.seen())
                .collect(),
            WhichEmails::Records(records) => records
                .iter()
                .filter_map(|record| find(&|email| email.record.as_ref() == Some(record)))
                .map(|kept| kept.seen())
                .collect(),
        };
        Ok(found)
    }

    async fn open(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        open: OpenEmail,
    ) -> Answer<Result<Email, Problem>> {
        let workspace = call.scope()?.workspace();
        let open = match open.check()? {
            Ok(open) => open,
            Err(problem) => return Ok(Err(problem)),
        };
        Ok(self.change(transaction, |state| state.open(workspace, open)))
    }

    async fn add_person(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        add: AddPerson,
    ) -> Answer<Result<Added, Problem>> {
        let workspace = call.scope()?.workspace();
        Ok(self.change(transaction, |state| state.add(workspace, add)))
    }

    async fn take_out(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        take: TakeOut,
    ) -> Answer<WillNotGo> {
        let workspace = call.scope()?.workspace();
        take.check()?;
        let is_theirs = |asked: &AddPerson| {
            let is_this_stay = take.stay.is_none_or(|stay| asked.stay == stay);
            asked.contact == take.contact && is_this_stay
        };
        Ok(self.change(transaction, |state| {
            let kept = state.find(workspace, take.email);
            let kept = kept.filter(|kept| kept.email.project == take.project);
            kept.map_or(WillNotGo { mails: 0 }, |kept| kept.let_go(is_theirs))
        }))
    }

    async fn stop(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        stop: StopEmail,
    ) -> Answer<WillNotGo> {
        let workspace = call.scope()?.workspace();
        stop.check()?;
        Ok(self.change(transaction, |state| state.stop(workspace, &stop)))
    }
}
