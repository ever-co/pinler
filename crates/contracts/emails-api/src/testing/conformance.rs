// SPDX-License-Identifier: Apache-2.0
//! What every implementation of this contract holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn a_record_has_one_e_mail() {
//!     conformance::opening(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, without any e-mail.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_approvals_api::{Approval, Approver, Covers, Fingerprint, People, PersonMark};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::Call;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_delivery_api::SenderId;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::{AudienceId, NoConsent};
use ever_pinler_templates_api::VersionId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, Transactions, call_in, two_workspaces};
use uuid::Uuid;

use crate::{
    AddPerson, Added, Email, EmailFinished, EmailId, EmailSends, EmailState, Ended, Figure, Halt,
    LeftOut, MAX_READ, NotMeasured, OpenEmail, ReadEmails, StopEmail, TakeOut, WhichEmails,
};

/// Something a yes names by its mark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marked<T> {
    /// Its id.
    pub id: T,
    /// Its mark.
    pub mark: Fingerprint,
}

/// What a suite needs of the thing it tests: its service, and what stands around it.
#[async_trait]
pub trait Bench: Transactions {
    /// The service under test.
    fn emails(&self) -> Arc<dyn EmailSends>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Makes a sender that is ready.
    async fn add_sender(&self, workspace: &Workspace, project: ProjectId) -> Marked<SenderId>;

    /// Saves these words as a text for news that nobody approved in `templates`.
    async fn add_text(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        words: &str,
    ) -> Marked<VersionId>;

    /// Makes an audience.
    async fn add_audience(&self, workspace: &Workspace, project: ProjectId) -> AudienceId;

    /// Makes a person who joined this audience, and left it again when `left` says so.
    async fn add_person(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        audience: AudienceId,
        left: bool,
    ) -> ContactId;

    /// The yes of a person to this. The module makes it with the library `approval-mark`.
    fn approve(&self, covers: Covers) -> Approval {
        let fingerprint = Fingerprint::parse("e".repeat(64)).expect("64 digits");
        Approval::issue(covers, fingerprint, Approver::LocalOwner, TEST_NOW)
    }

    /// Lets every mail that waits leave now, and waits until the service knows it.
    async fn send(&self, workspace: &Workspace);

    /// The events [`EmailFinished`] of this workspace, the oldest first.
    async fn finished(&self, workspace: &Workspace) -> Vec<EmailFinished>;
}

/// A project of Acme with all an e-mail needs, and what the steps below ask.
struct Desk<'a, B> {
    bench: &'a B,
    emails: Arc<dyn EmailSends>,
    acme: Workspace,
    birch: Workspace,
    project: ProjectId,
    audience: AudienceId,
    sender: Marked<SenderId>,
    text: Marked<VersionId>,
    call: Call,
}

/// The made-up step of a series with this number.
fn step(number: u64) -> RecordRef {
    let module = ModuleId::from_static("automation");
    let kind = RecordKind::from_static("step");
    RecordRef::new(module, kind, CountedIds::nth(0x57E_0000 + number))
}

/// The made-up stay of a person with this number.
const fn stay(number: u64) -> Uuid {
    CountedIds::nth(0x57A_0000 + number)
}

fn code_of<T: std::fmt::Debug>(answer: Result<T, Problem>) -> String {
    answer.expect_err("a refusal").code.into_owned()
}

impl<'a, B: Bench> Desk<'a, B> {
    async fn new(bench: &'a B) -> Self {
        let [acme, birch] = two_workspaces();
        let project = bench.add_project(&acme).await;
        let audience = bench.add_audience(&acme, project).await;
        let sender = bench.add_sender(&acme, project).await;
        let text = bench
            .add_text(&acme, project, "Three things to try first.")
            .await;
        Self {
            bench,
            emails: bench.emails(),
            call: call_in(&acme),
            acme,
            birch,
            project,
            audience,
            sender,
            text,
        }
    }

    async fn person(&self, left: bool) -> ContactId {
        self.bench
            .add_person(&self.acme, self.project, self.audience, left)
            .await
    }

    /// The e-mail of a step, as its module opens it.
    fn step(&self, number: u64) -> OpenEmail {
        OpenEmail {
            project: self.project,
            record: step(number),
            name: format!("Step {number}"),
            audience: self.audience,
            sender: self.sender.id,
            texts: vec![self.text.id],
            actor: Actor::LocalOwner,
        }
    }

    async fn try_open(&self, open: OpenEmail) -> Result<Email, Problem> {
        let transaction = self.bench.begin(self.acme.id).await;
        let opened = self.emails.open(&self.call, &transaction, open).await;
        self.bench.keep(transaction).await;
        opened.expect("an answer")
    }

    async fn open(&self, number: u64) -> EmailId {
        let opened = self.try_open(self.step(number)).await;
        opened.expect("an e-mail").id
    }

    /// A yes to whoever comes in, to these texts from this sender.
    fn yes_to(&self, texts: &[&Fingerprint], sender: &Fingerprint) -> Approval {
        let rule = Fingerprint::parse("d".repeat(64)).expect("64 digits");
        let texts = texts.iter().map(|mark| (*mark).clone()).collect();
        self.bench.approve(Covers {
            people: Some(People::WhoEnters {
                rule,
                most_a_day: None,
            }),
            sender: Some(sender.clone()),
            ..Covers::texts(texts)
        })
    }

    fn add(&self, email: EmailId, contact: ContactId, in_stay: u64) -> AddPerson {
        AddPerson {
            project: self.project,
            email,
            contact,
            stay: stay(in_stay),
            version: self.text.id,
            not_before: None,
            not_after: None,
            approval: self.yes_to(&[&self.text.mark], &self.sender.mark),
        }
    }

    async fn try_add(&self, add: AddPerson) -> Result<Added, Problem> {
        let transaction = self.bench.begin(self.acme.id).await;
        let added = self.emails.add_person(&self.call, &transaction, add).await;
        self.bench.keep(transaction).await;
        added.expect("an answer")
    }

    /// Adds somebody who gets it, and answers whether their mail was there before.
    async fn added(&self, email: EmailId, contact: ContactId, in_stay: u64) -> bool {
        let added = self.try_add(self.add(email, contact, in_stay)).await;
        match added.expect("added") {
            Added::Queued { was_there, .. } => was_there,
            Added::LeftOut(why) => panic!("left out: {}", why.code()),
        }
    }

    async fn take_out(&self, email: EmailId, contact: ContactId, in_stay: Option<u64>) -> u32 {
        let take = TakeOut {
            project: self.project,
            email,
            contact,
            stay: in_stay.map(stay),
            why: "They reached the goal.".to_owned(),
            actor: Actor::LocalOwner,
        };
        let transaction = self.bench.begin(self.acme.id).await;
        let taken = self.emails.take_out(&self.call, &transaction, take).await;
        self.bench.keep(transaction).await;
        taken.expect("an answer").mails
    }

    async fn stop(&self, email: EmailId) -> u32 {
        let stop = StopEmail {
            project: self.project,
            email,
            why: "The series ended.".to_owned(),
            actor: Actor::LocalOwner,
        };
        let transaction = self.bench.begin(self.acme.id).await;
        let stopped = self.emails.stop(&self.call, &transaction, stop).await;
        self.bench.keep(transaction).await;
        stopped.expect("an answer").mails
    }

    async fn read_in(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        which: WhichEmails,
    ) -> Vec<Email> {
        let ask = ReadEmails { project, which };
        let read = self.emails.read(&call_in(workspace), ask).await;
        read.expect("an answer")
    }

    async fn read(&self, email: EmailId) -> Email {
        let which = WhichEmails::Ids(vec![email]);
        let read = self.read_in(&self.acme, self.project, which).await;
        read.into_iter().next().expect("the e-mail")
    }

    /// People, waiting, sent, not sent and left out of an e-mail.
    async fn numbers(&self, email: EmailId) -> [u32; 5] {
        let read = self.read(email).await;
        let figures = read.figures;
        [
            read.people.expect("a number"),
            read.waiting,
            figures.sent,
            figures.not_sent,
            read.left_out,
        ]
    }
}

/// A record has one e-mail, which a second call brings up to date, and only its own project sees it.
pub async fn opening(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let first = desk.try_open(desk.step(1)).await.expect("an e-mail");
    assert_eq!((first.name.as_str(), first.why), ("Step 1", None));
    assert_eq!(first.state, EmailState::Sending);
    assert_eq!(first.record, Some(step(1)));
    assert_eq!(
        (first.people, first.waiting, first.left_out),
        (Some(0), 0, 0)
    );
    assert_eq!((first.first_at, first.last_at), (None, None));

    let renamed = OpenEmail {
        name: " Three things ".to_owned(),
        ..desk.step(1)
    };
    let second = desk.try_open(renamed).await.expect("an e-mail");
    assert_eq!(second.id, first.id, "the same e-mail");
    assert_eq!(second.name, "Three things");
    let other = desk.open(2).await;
    assert_ne!(other, first.id, "another record is another e-mail");

    let nameless = OpenEmail {
        name: "  ".to_owned(),
        ..desk.step(3)
    };
    assert_eq!(code_of(desk.try_open(nameless).await), "validation_failed");

    let by_record = WhichEmails::Records(vec![step(3), step(2), step(1)]);
    let read = desk
        .read_in(&desk.acme, desk.project, by_record.clone())
        .await;
    let ids: Vec<EmailId> = read.iter().map(|email| email.id).collect();
    assert_eq!(ids, [other, first.id], "in the order of the question");
    assert_eq!(read[1], desk.read(first.id).await);

    let elsewhere = bench.add_project(&desk.acme).await;
    let own = WhichEmails::Ids(vec![first.id, other]);
    for which in [by_record, own] {
        let birch = desk.read_in(&desk.birch, desk.project, which.clone()).await;
        assert_eq!(birch, [], "another workspace");
        let read = desk.read_in(&desk.acme, elsewhere, which).await;
        assert_eq!(read, [], "another project");
    }
    let many = ReadEmails {
        project: desk.project,
        which: WhichEmails::Ids(vec![first.id; MAX_READ + 1]),
    };
    let refused = desk.emails.read(&desk.call, many).await;
    assert_eq!(refused.expect_err("too many").code, "too_many");
}

/// A person gets one mail in each stay, however often somebody asks, and one who may not get it has a reason.
pub async fn adding(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let email = desk.open(1).await;
    let ines = desk.person(false).await;
    assert!(!desk.added(email, ines, 1).await);
    let later = AddPerson {
        not_before: Some(TEST_NOW + time::Duration::DAY),
        ..desk.add(email, ines, 1)
    };
    let again = desk.try_add(later).await.expect("added");
    let is_there = matches!(
        again,
        Added::Queued {
            was_there: true,
            ..
        }
    );
    assert!(is_there, "{again:?}");
    assert_eq!(desk.numbers(email).await, [1, 1, 0, 0, 0]);
    assert!(!desk.added(email, ines, 2).await, "another stay");
    assert_eq!(desk.numbers(email).await, [2, 2, 0, 0, 0]);

    let tom = desk.person(true).await;
    let why = Added::LeftOut(LeftOut::NoConsent(NoConsent::Left));
    for _ in 0..2 {
        let added = desk.try_add(desk.add(email, tom, 1)).await;
        assert_eq!(added, Ok(why.clone()));
    }
    assert_eq!(desk.numbers(email).await, [2, 2, 0, 0, 1]);

    let missing = EmailId(CountedIds::nth(0xBAD));
    let nowhere = desk.try_add(desk.add(missing, ines, 1)).await;
    assert_eq!(code_of(nowhere), "not_found");
    let elsewhere = AddPerson {
        project: bench.add_project(&desk.acme).await,
        ..desk.add(email, ines, 3)
    };
    assert_eq!(code_of(desk.try_add(elsewhere).await), "not_found");
}

/// Nothing is queued without the yes of a person to exactly this text, from this sender, for whoever comes in.
pub async fn approving(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let email = desk.open(1).await;
    let ines = desk.person(false).await;
    let news = desk
        .bench
        .add_text(&desk.acme, desk.project, "Something else.")
        .await;
    let other_sender = desk.bench.add_sender(&desk.acme, desk.project).await;

    let yes_to = |people| {
        desk.bench.approve(Covers {
            people,
            sender: Some(desk.sender.mark.clone()),
            ..Covers::texts(vec![desk.text.mark.clone()])
        })
    };
    let to_a_list = People::Snapshot {
        snapshot: Uuid::nil(),
        count: 1,
    };
    let refused = [
        desk.yes_to(&[&news.mark], &desk.sender.mark),
        desk.yes_to(&[&desk.text.mark], &other_sender.mark),
        yes_to(Some(People::One {
            person: PersonMark::of(ines),
        })),
        yes_to(Some(to_a_list)),
        yes_to(None),
    ];
    for approval in refused {
        let covers = approval.covers().clone();
        let add = AddPerson {
            approval,
            ..desk.add(email, ines, 1)
        };
        let code = code_of(desk.try_add(add).await);
        assert_eq!(code, "not_approved", "{covers:?}");
    }
    let not_of_it = AddPerson {
        version: news.id,
        approval: desk.yes_to(&[&news.mark], &desk.sender.mark),
        ..desk.add(email, ines, 1)
    };
    let code = code_of(desk.try_add(not_of_it.clone()).await);
    assert_eq!(code, "text_not_in_email");
    assert_eq!(desk.numbers(email).await, [0; 5], "nothing is noted");

    let both = OpenEmail {
        texts: vec![desk.text.id, news.id],
        ..desk.step(1)
    };
    desk.try_open(both).await.expect("the e-mail");
    let added = desk.try_add(not_of_it).await.expect("added");
    assert!(matches!(added, Added::Queued { .. }), "{added:?}");
}

/// What the caller undoes did not happen.
pub async fn undoing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let transaction = bench.begin(desk.acme.id).await;
    let opened = desk.emails.open(&desk.call, &transaction, desk.step(1));
    opened.await.expect("an answer").expect("an e-mail");
    bench.undo(transaction).await;
    let which = WhichEmails::Records(vec![step(1)]);
    let read = desk.read_in(&desk.acme, desk.project, which).await;
    assert_eq!(read, [], "an e-mail that was undone");

    let email = desk.open(1).await;
    let ines = desk.person(false).await;
    let transaction = bench.begin(desk.acme.id).await;
    let add = desk.add(email, ines, 1);
    let added = desk.emails.add_person(&desk.call, &transaction, add);
    added.await.expect("an answer").expect("added");
    bench.undo(transaction).await;
    assert_eq!(desk.numbers(email).await, [0; 5]);
    assert!(!desk.added(email, ines, 1).await, "it was never there");
}

/// Somebody who is taken out gets nothing that still waits, and what left has left.
pub async fn taking_out(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let email = desk.open(1).await;
    let ines = desk.person(false).await;
    let tom = desk.person(false).await;
    for in_stay in 1..=3 {
        desk.added(email, ines, in_stay).await;
    }
    desk.added(email, tom, 1).await;
    assert_eq!(desk.take_out(email, ines, Some(2)).await, 1);
    assert_eq!(desk.numbers(email).await, [4, 3, 0, 1, 0]);
    assert_eq!(desk.take_out(email, ines, None).await, 2);
    assert_eq!(desk.take_out(email, ines, None).await, 0, "once is enough");
    assert_eq!(desk.numbers(email).await, [4, 1, 0, 3, 0]);

    bench.send(&desk.acme).await;
    assert_eq!(desk.numbers(email).await, [4, 0, 1, 3, 0]);
    assert_eq!(desk.take_out(email, tom, None).await, 0, "it left");
    assert_eq!(desk.numbers(email).await, [4, 0, 1, 3, 0]);
    let missing = EmailId(CountedIds::nth(0xBAD));
    assert_eq!(desk.take_out(missing, tom, None).await, 0);
}

/// A stop is for ever: what waits does not go, nobody comes in, and others hear of it once.
pub async fn stopping(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let email = desk.open(1).await;
    let ines = desk.person(false).await;
    desk.added(email, ines, 1).await;
    bench.send(&desk.acme).await;
    for in_stay in 2..=3 {
        desk.added(email, ines, in_stay).await;
    }
    assert_eq!(desk.stop(email).await, 2);
    bench.send(&desk.acme).await;
    assert_eq!(desk.numbers(email).await, [3, 0, 1, 2, 0]);
    let read = desk.read(email).await;
    assert_eq!(
        (read.state, read.why),
        (EmailState::Stopped, Some(Halt::APerson))
    );

    let late = desk.try_add(desk.add(email, ines, 4)).await;
    assert_eq!(code_of(late), "email_stopped");
    let reopened = desk.try_open(desk.step(1)).await;
    assert_eq!(code_of(reopened), "email_stopped");
    assert_eq!(desk.stop(email).await, 0, "once is enough");

    let finished = bench.finished(&desk.acme).await;
    let [event] = finished.as_slice() else {
        panic!("one event for one end, not {finished:?}");
    };
    assert_eq!(event.about.send_id, email);
    assert_eq!(event.about.record, Some(step(1)));
    assert_eq!(event.how, Ended::Stopped(Halt::APerson));
    assert_eq!((event.sent, event.not_sent), (1, 2));
}

/// A figure is a number somebody counted or the reason why there is none.
pub async fn counting(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let email = desk.open(1).await;
    let every = |email: &Email| {
        let figures = email.figures;
        [
            figures.arrived,
            figures.came_back,
            figures.clicked,
            figures.answered,
            figures.spam,
            figures.left,
        ]
    };
    let nothing = Figure::NotMeasured(NotMeasured::NothingSent);
    let not_opened = Figure::NotMeasured(NotMeasured::NoPicture);
    desk.added(email, desk.person(false).await, 1).await;
    let before = desk.read(email).await;
    assert_eq!(every(&before), [nothing; 6], "before the first mail");
    assert_eq!(before.figures.opened, not_opened);

    bench.send(&desk.acme).await;
    let after = desk.read(email).await;
    assert_eq!(after.figures.sent, 1);
    assert_eq!(after.first_at, after.last_at, "one mail");
    assert!(after.first_at.is_some());
    assert_eq!(after.figures.opened, not_opened);
    for figure in every(&after) {
        assert_ne!(figure, nothing, "after the first mail");
    }
}
