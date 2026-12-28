// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite, and the suite notices each fault planted into it.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ever_pinler_approvals_api::{Covers, Fingerprint, People};
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_delivery_api::SenderId;
use ever_pinler_emails_api::testing::FakeEmails;
use ever_pinler_emails_api::testing::conformance::{self, Bench, Marked};
use ever_pinler_emails_api::{
    AddPerson, Added, Email, EmailFigures, EmailFinished, EmailSends, EmailState, Figure, LeftOut,
    MAX_READ, OpenEmail, ReadEmails, StopEmail, TakeOut, WhichEmails, WillNotGo,
};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::{AudienceId, NoConsent};
use ever_pinler_templates_api::VersionId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, TEST_NOW, Transactions};
use uuid::Uuid;

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    ShowsEveryProject,
    MakesAnotherEmail,
    TakesAnyName,
    ReadsAnyNumber,
    QueuesTwice,
    ForgetsTheStay,
    WritesToWhoLeft,
    TakesAnyYes,
    TakesAnyText,
    KeepsWhatIsUndone,
    TakesOutEveryStay,
    GoesOnAfterTheStop,
    SaysNothingAtTheEnd,
    SaysItTwice,
    WritesZeros,
    MeasuresNothingEver,
}

#[derive(Default)]
struct Around {
    counted: u64,
    projects: Vec<ProjectId>,
    marks: Vec<(SenderId, Fingerprint)>,
    texts: Vec<(VersionId, Fingerprint)>,
}

struct Emails {
    inner: FakeEmails,
    fault: Fault,
    around: Arc<Mutex<Around>>,
}

impl Emails {
    /// The call with a yes that covers whatever it asks for.
    fn with_a_yes(&self, add: &mut AddPerson) {
        let around = self.around.lock().expect("what stands around");
        let texts = around.texts.iter().map(|(_, mark)| mark.clone());
        let covers = Covers {
            people: Some(People::WhoEnters {
                rule: mark_of(0),
                most_a_day: None,
            }),
            sender: around.marks.first().map(|(_, mark)| mark.clone()),
            ..Covers::texts(texts.collect())
        };
        drop(around);
        add.approval = FakeBench::with(Fault::None).approve(covers);
    }

    fn change(&self, mut emails: Vec<Email>) -> Vec<Email> {
        for email in &mut emails {
            let figures = &mut email.figures;
            match self.fault {
                Fault::WritesZeros if email.first_at.is_none() => {
                    figures.clicked = Figure::counted(0);
                }
                Fault::MeasuresNothingEver => *figures = nothing_but_numbers(*figures),
                _ => {}
            }
        }
        emails
    }
}

const fn nothing_but_numbers(figures: EmailFigures) -> EmailFigures {
    EmailFigures {
        sent: figures.sent,
        not_sent: figures.not_sent,
        unknown: figures.unknown,
        ..EmailFigures::nothing_sent()
    }
}

#[async_trait]
impl EmailSends for Emails {
    async fn read(&self, call: &Call, mut ask: ReadEmails) -> Answer<Vec<Email>> {
        if let (Fault::ReadsAnyNumber, WhichEmails::Ids(ids)) = (self.fault, &mut ask.which) {
            ids.truncate(MAX_READ);
        }
        if self.fault != Fault::ShowsEveryProject {
            return Ok(self.change(self.inner.read(call, ask).await?));
        }
        let projects = self.around.lock().expect("the projects").projects.clone();
        let mut every = Vec::new();
        for project in projects {
            let ask = ReadEmails {
                project,
                ..ask.clone()
            };
            every.extend(self.inner.read(call, ask).await?);
        }
        Ok(every)
    }

    async fn open(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut open: OpenEmail,
    ) -> Answer<Result<Email, Problem>> {
        match self.fault {
            Fault::MakesAnotherEmail => {
                let mut around = self.around.lock().expect("what stands around");
                around.counted += 1;
                open.record.id = CountedIds::nth(0xBAD_0000 + around.counted);
            }
            Fault::TakesAnyName if open.name.trim().is_empty() => {
                "E-mail".clone_into(&mut open.name);
            }
            Fault::KeepsWhatIsUndone => {
                let own = FakeTransaction::begin();
                let opened = self.inner.open(call, &own, open).await;
                own.keep();
                return opened;
            }
            _ => {}
        }
        self.inner.open(call, transaction, open).await
    }

    async fn add_person(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut add: AddPerson,
    ) -> Answer<Result<Added, Problem>> {
        match self.fault {
            Fault::QueuesTwice => {
                let mut around = self.around.lock().expect("what stands around");
                around.counted += 1;
                add.stay = CountedIds::nth(0xBAD_0000 + around.counted);
            }
            Fault::ForgetsTheStay => add.stay = Uuid::nil(),
            Fault::TakesAnyYes => self.with_a_yes(&mut add),
            Fault::TakesAnyText => {
                let around = self.around.lock().expect("what stands around");
                add.version = around.texts[0].0;
                drop(around);
                self.with_a_yes(&mut add);
            }
            _ => {}
        }
        self.inner.add_person(call, transaction, add).await
    }

    async fn take_out(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut take: TakeOut,
    ) -> Answer<WillNotGo> {
        if self.fault == Fault::TakesOutEveryStay {
            take.stay = None;
        }
        self.inner.take_out(call, transaction, take).await
    }

    async fn stop(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        stop: StopEmail,
    ) -> Answer<WillNotGo> {
        if self.fault == Fault::GoesOnAfterTheStop {
            return Ok(WillNotGo { mails: 2 });
        }
        self.inner.stop(call, transaction, stop).await
    }
}

struct FakeBench {
    inner: FakeEmails,
    fault: Fault,
    around: Arc<Mutex<Around>>,
}

fn mark_of(number: u64) -> Fingerprint {
    Fingerprint::parse(format!("{number:064x}")).expect("64 digits")
}

impl FakeBench {
    fn with(fault: Fault) -> Self {
        Self {
            inner: FakeEmails::new(),
            fault,
            around: Arc::default(),
        }
    }

    fn next(&self) -> (Uuid, Fingerprint) {
        let mut around = self.around.lock().expect("what stands around");
        around.counted += 1;
        let number = around.counted;
        (CountedIds::nth(0xA0_0000 + number), mark_of(number))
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
    fn emails(&self) -> Arc<dyn EmailSends> {
        if self.fault == Fault::None {
            return Arc::new(self.inner.clone());
        }
        Arc::new(Emails {
            inner: self.inner.clone(),
            fault: self.fault,
            around: Arc::clone(&self.around),
        })
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        let project = ProjectId(self.next().0);
        let mut around = self.around.lock().expect("what stands around");
        around.projects.push(project);
        project
    }

    async fn add_sender(&self, _: &Workspace, _: ProjectId) -> Marked<SenderId> {
        let (id, mark) = self.next();
        let id = SenderId(id);
        self.inner.know_sender(id, mark.clone());
        let mut around = self.around.lock().expect("what stands around");
        around.marks.push((id, mark.clone()));
        Marked { id, mark }
    }

    async fn add_text(&self, _: &Workspace, _: ProjectId, _: &str) -> Marked<VersionId> {
        let (id, mark) = self.next();
        let id = VersionId(id);
        self.inner.know_text(id, mark.clone());
        let mut around = self.around.lock().expect("what stands around");
        around.texts.push((id, mark.clone()));
        Marked { id, mark }
    }

    async fn add_audience(&self, _: &Workspace, _: ProjectId) -> AudienceId {
        AudienceId(self.next().0)
    }

    async fn add_person(
        &self,
        _: &Workspace,
        _: ProjectId,
        _: AudienceId,
        left: bool,
    ) -> ContactId {
        let contact = ContactId(self.next().0);
        if left && self.fault != Fault::WritesToWhoLeft {
            let why = LeftOut::NoConsent(NoConsent::Left);
            self.inner.leave_out(contact, why);
        }
        contact
    }

    async fn send(&self, _: &Workspace) {
        self.inner.send(TEST_NOW);
    }

    async fn finished(&self, _: &Workspace) -> Vec<EmailFinished> {
        let mut finished = self.inner.finished();
        match self.fault {
            Fault::SaysNothingAtTheEnd => finished.clear(),
            Fault::SaysItTwice => finished.extend(finished.clone()),
            _ => {}
        }
        finished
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
        opening, adding, approving, undoing, taking_out, stopping, counting,
    )
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(failed(Fault::None).await, [] as [&str; 0]);
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let table = [
        (Fault::ShowsEveryProject, "opening"),
        (Fault::MakesAnotherEmail, "opening"),
        (Fault::TakesAnyName, "opening"),
        (Fault::ReadsAnyNumber, "opening"),
        (Fault::QueuesTwice, "adding"),
        (Fault::ForgetsTheStay, "adding"),
        (Fault::WritesToWhoLeft, "adding"),
        (Fault::TakesAnyYes, "approving"),
        (Fault::TakesAnyText, "approving"),
        (Fault::KeepsWhatIsUndone, "undoing"),
        (Fault::TakesOutEveryStay, "taking_out"),
        (Fault::GoesOnAfterTheStop, "stopping"),
        (Fault::SaysNothingAtTheEnd, "stopping"),
        (Fault::SaysItTwice, "stopping"),
        (Fault::WritesZeros, "counting"),
        (Fault::MeasuresNothingEver, "counting"),
    ];
    for (fault, case) in table {
        let failed = failed(fault).await;
        assert!(
            failed.contains(&case),
            "{fault:?} fails {failed:?}, not {case}"
        );
    }
}

#[tokio::test]
async fn a_test_of_another_module_pauses_and_measures() {
    let bench = FakeBench::with(Fault::None);
    let [acme, _] = ever_pinler_test_utils::two_workspaces();
    let project = bench.add_project(&acme).await;
    let sender = bench.add_sender(&acme, project).await;
    let text = bench.add_text(&acme, project, "Hello").await;
    let open = OpenEmail {
        project,
        record: ever_pinler_core::record::RecordRef::new(
            ever_pinler_core::name::ModuleId::from_static("automation"),
            ever_pinler_core::name::RecordKind::from_static("step"),
            Uuid::nil(),
        ),
        name: "Hello".to_owned(),
        audience: bench.add_audience(&acme, project).await,
        sender: sender.id,
        texts: vec![text.id],
        actor: ever_pinler_core::actor::Actor::LocalOwner,
    };
    let call = ever_pinler_test_utils::call_in(&acme);
    let own = FakeTransaction::begin();
    let opened = bench.inner.open(&call, &own, open).await;
    let email = opened.expect("an answer").expect("an e-mail").id;
    own.keep();
    let halt = ever_pinler_emails_api::Halt::TooManyFailed;
    bench.inner.pause(email, halt);
    let clicked = Figure::counted(12);
    let measure = |figures: &mut EmailFigures| figures.clicked = clicked;
    bench.inner.measure(email, measure);
    let ask = ReadEmails {
        project,
        which: WhichEmails::Ids(vec![email]),
    };
    let read = bench.inner.read(&call, ask).await.expect("an answer");
    assert_eq!(
        (read[0].state, read[0].why),
        (EmailState::Paused, Some(halt))
    );
    assert_eq!(read[0].figures.clicked, clicked);
    assert_eq!(bench.inner.people_of(email), []);
}
