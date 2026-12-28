// SPDX-License-Identifier: Apache-2.0
//! What whoever fills `delivery.send@1` and `delivery.senders@1` holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn each_reason_blocks_what_the_table_says() {
//!     sending::table(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own.

use std::borrow::Cow;
use std::iter::successors;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_approvals_api::{Covers, Pace, People, PurposeKind};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::Call;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::DeclName;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_mail_api::{Address, MessageId};
use ever_pinler_people_api::Basis;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::AudienceId;
use ever_pinler_templates_api::{FinishedMessage, GoesTo, NumberedLink, Part};
use ever_pinler_test_utils::{CountedIds, TEST_NOW, call_in, two_workspaces};
use time::{Duration, OffsetDateTime};

use super::conformance;
use super::letters::{Letters, finished, test_mark, test_record};
use super::post::{ServiceDoes, TakenMail};
use crate::{
    AddEntry, Addressee, AfterLostAnswer, AskBlocks, AskComing, AskGoodHours, AskMay, AskReady,
    BlockReason, ComingDay, DAYS_OF_REACTIONS, DeliverySend, DeliverySenders, EntryFor,
    EntryReason, FindMessages, FoundMail, GoodHour, GroupId, Level, ListSenders, MAX_DAYS_AHEAD,
    MayWrite, Measures, MessageStanding, MessageState, MessagesOf, NewMessage, NotSent, NoteReport,
    PauseMessages, PauseReason, Purpose, QueueMessages, Queued, REACTIONS_NEEDED, ReadMessages,
    Sender, SenderFace, SenderId, SenderState, SentMessageId, ServiceReason, StillWanted,
    StopMessages, To, WaitReason, WhichMail, Why, footer_missing, key_in_use, letter_pace,
    not_approved, reminded_already, sender_not_found, too_many_waiting,
};

const NEWS: AudienceId = AudienceId(CountedIds::nth(0xA0D_0001));

const KINDS: [PurposeKind; 4] = [
    PurposeKind::Service,
    PurposeKind::Marketing,
    PurposeKind::Outreach,
    PurposeKind::Reply,
];

/// What the suite needs beside the bench of the list: both services, and what stands around them.
#[async_trait]
pub trait Bench: conformance::Bench {
    /// The service that sends.
    fn send(&self) -> Arc<dyn DeliverySend>;

    /// The service that tells the senders.
    fn senders(&self) -> Arc<dyn DeliverySenders>;

    /// Makes a sender of a project that has everything. The first one is the default.
    async fn add_sender(&self, workspace: &Workspace, project: ProjectId, name: &str) -> Sender;

    /// Changes what people see of a sender.
    async fn change_sender(&self, id: SenderId, face: SenderFace);

    /// Says how far a sender is, and why it is paused.
    async fn set_sender(&self, id: SenderId, state: SenderState, paused: Option<PauseReason>);

    /// Says in which time zone a sender counts, and what it measures.
    async fn count_in(&self, id: SenderId, time_zone: &str, measures: Measures);

    /// Lets so many people click or answer at this time. The suite does so for senders that count in UTC. That an hour is
    /// one in the time zone of the sender is a test of the module's own: 23:30 UTC on a Sunday is a Monday in Auckland.
    async fn react(&self, id: SenderId, at: OffsetDateTime, count: u32);

    /// Says that the owner of a proof stands by it.
    async fn stand_by(&self, purpose: &Purpose);

    /// Says that no owner stands by a proof of this person any more.
    async fn end_proofs(&self, contact: ContactId);

    /// Says whether the country of a person asks for consent first.
    async fn ask_consent_first(&self, contact: ContactId, asks: bool);

    /// Says whether only a host of source code gave the address of a person.
    async fn came_from_a_host(&self, contact: ContactId, did: bool);

    /// Says at which address a person with an account confirmed that they read mail.
    async fn confirm_address(&self, actor: Actor, address: &str);

    /// Says what an owner of messages answers, or that it does not answer.
    async fn owner_says(&self, name: DeclName, answer: Option<StillWanted>);

    /// Says what the mail service does with the next mail.
    async fn service_does(&self, does: ServiceDoes);

    /// Lets this many messages wait in one workspace.
    async fn let_wait(&self, most: usize);

    /// Sends what may go at this time.
    async fn work(&self, now: OffsetDateTime);

    /// Every mail the service took, in the order it got them.
    async fn taken(&self) -> Vec<TakenMail>;
}

/// A project of Acme with a sender, and what the steps below need.
struct Desk<'a, B> {
    bench: &'a B,
    send: Arc<dyn DeliverySend>,
    acme: Workspace,
    boats: ProjectId,
    sender: Sender,
    call: Call,
}

const fn group(number: u64) -> GroupId {
    GroupId(CountedIds::nth(0x640_0000 + number))
}

fn blocked(reason: BlockReason) -> Why {
    Why::NotSent(NotSent::Blocked(reason))
}

/// What speaks against writing to somebody, at which level.
fn refused(answer: &MayWrite) -> Vec<(Level, BlockReason)> {
    let blocks = match answer {
        MayWrite::DoNotWrite(blocks) => blocks.as_slice(),
        _ => &[],
    };
    let each = blocks.iter().map(|block| (block.level, block.reason));
    each.collect()
}

impl<'a, B: Bench> Desk<'a, B> {
    async fn new(bench: &'a B) -> Self {
        let [acme, _] = two_workspaces();
        let boats = bench.add_project(&acme).await;
        Self {
            bench,
            send: bench.send(),
            boats,
            sender: bench.add_sender(&acme, boats, "Ada at Acme").await,
            call: call_in(&acme),
            acme,
        }
    }

    async fn person(&self, address: &str) -> ContactId {
        let (bench, addresses) = (self.bench, [address]);
        let ids = bench.add_person(&self.acme, self.boats, &addresses).await;
        ids[0]
    }

    fn letters(&self, contact: ContactId) -> Letters {
        Letters {
            project: self.boats,
            sender: self.sender.id,
            sender_mark: self.sender.mark.clone(),
            audience: NEWS,
            contact,
        }
    }

    /// A message with a proof its owner stands by.
    async fn message(&self, contact: ContactId, kind: PurposeKind, text: &str) -> NewMessage {
        let message = self.letters(contact).message(kind, text);
        self.bench.stand_by(&message.purpose).await;
        message
    }

    async fn try_queue(&self, messages: Vec<NewMessage>) -> Result<Vec<Queued>, Problem> {
        let transaction = self.bench.begin(self.acme.id).await;
        let asked = QueueMessages { messages };
        let queued = self.send.queue(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        queued.expect("an answer")
    }

    /// Queues a message that is a mistake of the caller, and answers what it is called.
    async fn mistake(&self, message: NewMessage) -> Cow<'static, str> {
        let transaction = self.bench.begin(self.acme.id).await;
        let messages = vec![message];
        let asked = QueueMessages { messages };
        let queued = self.send.queue(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        queued.expect_err("a mistake of the caller").code
    }

    async fn queue(&self, message: NewMessage) -> SentMessageId {
        let queued = self.try_queue(vec![message]).await.expect("queued");
        queued[0].standing.id
    }

    /// Queues a message, sends what may go now, and says where it is then.
    async fn sent_now(&self, message: NewMessage) -> MessageStanding {
        let id = self.queue(message).await;
        self.bench.work(TEST_NOW).await;
        self.now(id).await
    }

    async fn now(&self, id: SentMessageId) -> MessageStanding {
        let asked = ReadMessages {
            project: self.boats,
            messages: vec![id],
        };
        let read = self.send.read(&self.call, asked).await.expect("an answer");
        read.into_iter().next().expect("the message is there")
    }

    async fn count_taken(&self) -> usize {
        self.bench.taken().await.len()
    }

    /// The number of a message each time the mail service got it.
    async fn numbers(&self, id: SentMessageId) -> Vec<MessageId> {
        let taken = self.bench.taken().await.into_iter();
        let of_it = taken.filter(|mail| mail.id == id);
        of_it.map(|mail| mail.number).collect()
    }

    /// What is found of these mails, for the workspace of this call.
    async fn find(&self, call: &Call, mails: &[WhichMail]) -> Vec<FoundMail> {
        let asked = FindMessages {
            mails: mails.to_vec(),
        };
        self.send.find(call, asked).await.expect("an answer")
    }

    async fn pause(&self, which: MessagesOf, is_paused: bool) -> u64 {
        let asked = PauseMessages {
            project: self.boats,
            which,
            actor: Actor::LocalOwner,
        };
        let transaction = self.bench.begin(self.acme.id).await;
        let changed = if is_paused {
            self.send.hold(&self.call, &transaction, asked).await
        } else {
            self.send.release(&self.call, &transaction, asked).await
        };
        self.bench.keep(transaction).await;
        changed.expect("an answer").messages
    }

    fn stop_of(&self, which: MessagesOf) -> StopMessages {
        StopMessages {
            project: self.boats,
            which,
            why: "They called us.".to_owned(),
            actor: Actor::LocalOwner,
        }
    }

    async fn put_on_the_list(&self, contact: ContactId, reason: EntryReason) -> u64 {
        let levels = [Level::Workspace, Level::Project, Level::Audience(NEWS)];
        let level = levels.into_iter().find(|one| reason.goes_as_far_as(*one));
        let entry = AddEntry {
            project: self.boats,
            who: EntryFor::Contact(contact),
            level: level.expect("every reason has a level"),
            reason,
            at: TEST_NOW,
            because: None,
            note: None,
            actor: Actor::LocalOwner,
        };
        let transaction = self.bench.begin(self.acme.id).await;
        let list = self.bench.suppression();
        let added = list.add(&self.call, &transaction, entry).await;
        self.bench.keep(transaction).await;
        added.expect("an answer").expect("an entry").stopped
    }

    /// Makes a person against whom this reason speaks.
    async fn person_with(&self, reason: BlockReason, address: &str) -> ContactId {
        let bench = self.bench;
        match reason {
            BlockReason::Example => {
                let example = bench.add_example(&self.acme, self.boats, address);
                return example.await;
            }
            BlockReason::NoAddress => {
                return bench.add_person(&self.acme, self.boats, &[]).await[0];
            }
            _ => {}
        }
        let contact = self.person(address).await;
        match reason {
            BlockReason::SourceForbids => bench.came_from_a_host(contact, true).await,
            BlockReason::Country => bench.ask_consent_first(contact, true).await,
            _ => {}
        }
        let entry = EntryReason::ALL.into_iter();
        let entry = entry.map(|one| (one, BlockReason::from(one)));
        for (entry, _) in entry.filter(|(_, own)| *own == reason) {
            self.put_on_the_list(contact, entry).await;
        }
        contact
    }
}

/// Each of the 14 reasons speaks against exactly the purposes the table names, whether the projects are separate clients or
/// not.
pub async fn table(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    bench.leave_out_shared(&desk.acme, desk.boats).await;
    let mut number = 0;
    for is_separate in [false, true] {
        bench.separate_clients(&desk.acme, is_separate).await;
        for reason in BlockReason::ALL {
            for kind in KINDS {
                number += 1;
                let address = match reason {
                    BlockReason::SharedAddress => format!("info@company-{number}.example.com"),
                    _ => format!("person-{number}@example.com"),
                };
                let contact = desk.person_with(reason, &address).await;
                let message = desk
                    .message(contact, kind, &format!("Hello {number}"))
                    .await;
                if reason == BlockReason::NoProof {
                    bench.end_proofs(contact).await;
                }
                let is_blocked = message.purpose.is_blocked_by(reason, TEST_NOW);
                let standing = desk.sent_now(message).await;
                let expected = if is_blocked {
                    (MessageState::Blocked, Some(blocked(reason)))
                } else {
                    (MessageState::Sent, None)
                };
                let found = (standing.state, standing.why);
                assert_eq!(found, expected, "{reason:?} against {kind:?}");
            }
        }
    }
}

/// The steps are asked in their order, and the first "no" ends it.
pub async fn order(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let expected = [
        (MessageState::Blocked, Some(blocked(BlockReason::Complaint))),
        (MessageState::Blocked, Some(blocked(BlockReason::NoProof))),
        (MessageState::Blocked, Some(blocked(BlockReason::Country))),
        (
            MessageState::Held,
            Some(Why::Waits(WaitReason::SenderPaused)),
        ),
        (MessageState::Sent, None),
    ];
    for (first, expected) in expected.into_iter().enumerate() {
        let contact = desk.person(&format!("order-{first}@example.com")).await;
        let text = format!("Step {first}");
        let message = desk.message(contact, PurposeKind::Outreach, &text).await;
        if first < 1 {
            desk.put_on_the_list(contact, EntryReason::Complaint).await;
        }
        if first < 2 {
            bench.end_proofs(contact).await;
        }
        bench.ask_consent_first(contact, first < 3).await;
        let paused = (first < 4).then_some(PauseReason::ByHand);
        let state = if first < 4 {
            SenderState::Paused
        } else {
            SenderState::Open
        };
        bench.set_sender(desk.sender.id, state, paused).await;
        let standing = desk.sent_now(message).await;
        assert_eq!((standing.state, standing.why), expected, "step {first}");
        let sentence = standing.sentence.unwrap_or_default();
        assert_eq!(sentence.is_empty(), standing.why.is_none());
        assert!(!sentence.contains(['{', '}']), "{sentence}");
    }
}

/// One key is one message, and one wrong message refuses the whole call.
pub async fn keys(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person("ines@example.com").await;
    let hello = desk.message(ines, PurposeKind::Marketing, "Hello").await;
    let twice = vec![hello.clone(), hello.clone()];
    let queued = desk.try_queue(twice).await.expect("queued");
    let was_there: Vec<bool> = queued.iter().map(|one| one.was_there).collect();
    assert_eq!(was_there, [false, true]);
    assert_eq!(queued[0].standing.id, queued[1].standing.id);
    assert_eq!(queued[0].standing.state, MessageState::Waiting);
    let again = desk.try_queue(vec![hello.clone()]).await.expect("queued");
    assert!(again[0].was_there);

    let other = desk.message(ines, PurposeKind::Marketing, "Bye").await;
    let mut same_key = other.clone();
    same_key.key.clone_from(&hello.key);
    assert_eq!(desk.try_queue(vec![same_key]).await, Err(key_in_use()));

    let mut nobody = desk.message(ines, PurposeKind::Marketing, "No").await;
    nobody.sender = SenderId(CountedIds::nth(9));
    let refused = desk.try_queue(vec![other.clone(), nobody]).await;
    assert_eq!(refused, Err(sender_not_found()));
    let transaction = bench.begin(desk.acme.id).await;
    let messages = vec![other.clone()];
    let asked = QueueMessages { messages };
    let undone = desk.send.queue(&desk.call, &transaction, asked).await;
    assert!(undone.expect("an answer").is_ok());
    bench.undo(transaction).await;
    let queued = desk.try_queue(vec![other]).await.expect("queued");
    assert!(!queued[0].was_there, "neither call kept it");
    bench.work(TEST_NOW).await;
    assert_eq!(desk.count_taken().await, 2);
    bench.work(TEST_NOW).await;
    assert_eq!(desk.count_taken().await, 2, "each goes out once");
}

/// Only exactly what a person said yes to goes out, also when something changes while it waits.
pub async fn approval(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person("ines@example.com").await;
    let waits = desk.message(ines, PurposeKind::Reply, "Thank you").await;
    let id = desk.queue(waits).await;
    let mut changed = desk.message(ines, PurposeKind::Marketing, "Hello").await;
    changed.message = finished(PurposeKind::Marketing, "Something else");
    assert_eq!(desk.try_queue(vec![changed]).await, Err(not_approved()));

    let face = SenderFace {
        postal_address: None,
        ..desk.sender.face.clone()
    };
    bench.change_sender(desk.sender.id, face).await;
    let before = desk.message(ines, PurposeKind::Marketing, "Again").await;
    assert_eq!(desk.try_queue(vec![before]).await, Err(not_approved()));
    bench.work(TEST_NOW).await;
    let standing = desk.now(id).await;
    assert_eq!(standing.why, Some(blocked(BlockReason::NoProof)));

    let project = desk.boats;
    let senders = bench.senders();
    let listed = senders.list(&desk.call, ListSenders { project }).await;
    let sender = listed.expect("an answer").remove(0);
    assert_ne!(
        sender.mark, desk.sender.mark,
        "another footer, another mark"
    );
    let letters = Letters {
        sender_mark: sender.mark,
        ..desk.letters(ines)
    };
    let without_street = letters.message(PurposeKind::Marketing, "Once more");
    let refused = desk.try_queue(vec![without_street]).await;
    assert_eq!(refused, Err(footer_missing()));
}

/// A proof is about one person in one project. A message to anybody else is a mistake of the caller, also when a person said
/// yes to it, and nothing of it is kept.
pub async fn proof_of_another(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let elsewhere = bench.add_project(&desk.acme).await;
    let ines = desk.person("ines@example.com").await;
    let bo = desk.person("bo@example.com").await;
    for kind in [
        PurposeKind::Marketing,
        PurposeKind::Outreach,
        PurposeKind::Reply,
    ] {
        let text = format!("{kind:?}");
        let to_ines = desk.message(ines, kind, &text).await;
        let approval = desk.letters(bo).approval(&text);
        let purpose = match to_ines.purpose.clone() {
            Purpose::Marketing { proof, .. } => Purpose::Marketing { proof, approval },
            Purpose::Outreach { proof, .. } => Purpose::Outreach { proof, approval },
            Purpose::Reply { proof, .. } => Purpose::Reply { proof, approval },
            service @ Purpose::Service { .. } => service,
        };
        let to_bo = NewMessage {
            to: To::Contact(bo),
            purpose,
            ..to_ines.clone()
        };
        let refused = desk.mistake(to_bo).await;
        assert_eq!(refused, "wrong_message", "{kind:?} to another");
        let from_elsewhere = NewMessage {
            project: elsewhere,
            ..to_ines
        };
        let refused = desk.mistake(from_elsewhere).await;
        assert_eq!(refused, "wrong_message", "{kind:?} of another project");
    }
    bench.work(TEST_NOW).await;
    assert_eq!(desk.count_taken().await, 0);
}

/// One sender writes 20 letters a day, a yes can ask for fewer, and a letter gets one reminder.
pub async fn letters(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let most = letter_pace().letters_a_day;
    let mut last = None;
    for number in 0..=most {
        let contact = desk.person(&format!("letter-{number}@example.com")).await;
        let text = format!("Letter {number}");
        let message = desk.message(contact, PurposeKind::Outreach, &text).await;
        last = Some(desk.sent_now(message).await);
    }
    let last = last.expect("one more than a day has");
    assert_eq!(last.why, Some(Why::Waits(WaitReason::LettersFull)));
    let tomorrow = TEST_NOW + Duration::DAY;
    assert!(last.until.is_some_and(|until| until <= tomorrow));
    bench.work(tomorrow).await;
    assert_eq!(desk.now(last.id).await.state, MessageState::Sent);

    let snapshot = People::Snapshot {
        snapshot: CountedIds::nth(0x54A_0001),
        count: 3,
    };
    let covers = Covers {
        people: Some(snapshot),
        sender: Some(desk.sender.mark.clone()),
        pace: Some(Pace {
            most_a_day: Some(2),
            ..Pace::default()
        }),
        ..Covers::texts(vec![test_mark("Spring")])
    };
    let mut standings = Vec::new();
    for number in 0..3 {
        let contact = desk.person(&format!("spring-{number}@example.com")).await;
        let mut message = desk
            .message(contact, PurposeKind::Marketing, "Spring")
            .await;
        if let Purpose::Marketing { approval, .. } = &mut message.purpose {
            *approval = desk.letters(contact).approval_of(covers.clone());
        }
        message.key = format!("emails:spring:{number}");
        let id = desk.queue(message).await;
        bench.work(tomorrow).await;
        standings.push(desk.now(id).await.why);
    }
    let waits = Some(Why::Waits(WaitReason::ApprovalPace));
    assert_eq!(standings, [None, None, waits]);
}

/// A letter gets one reminder, also when the second one does not call itself so.
pub async fn reminders(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let bo = desk.person("bo@example.com").await;
    let letter = async |text: &str| desk.message(bo, PurposeKind::Outreach, text).await;
    let first = desk.queue(letter("First").await).await;
    let second = letter("Second").await;
    desk.queue(second).await;
    let third = letter("Third").await;
    assert_eq!(desk.try_queue(vec![third]).await, Err(reminded_already()));
    let mut elsewhere = letter("Fourth").await;
    elsewhere.record = test_record(2);
    elsewhere.reminds_of = Some(first);
    let refused = desk.try_queue(vec![elsewhere]).await;
    assert_eq!(refused, Err(reminded_already()));
    let mut about_other = letter("Fifth").await;
    about_other.record = test_record(3);
    assert!(desk.try_queue(vec![about_other]).await.is_ok());
}

/// A message that names an owner goes only after a yes. No answer is never a yes.
pub async fn owners(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person("ines@example.com").await;
    let owner = DeclName::from_static("automation.enrolments");
    let mut message = desk.message(ines, PurposeKind::Marketing, "Step 1").await;
    message.owner = Some(owner.clone());
    let standing = desk.sent_now(message).await;
    let not_answered = Some(Why::Waits(WaitReason::NotAnswered));
    assert_eq!(standing.why, not_answered, "nobody declared it");
    bench.owner_says(owner.clone(), None).await;
    bench.work(TEST_NOW).await;
    assert_eq!(desk.now(standing.id).await.why, not_answered);
    let why = "They answered.".to_owned();
    let no = StillWanted::No { why };
    bench.owner_says(owner.clone(), Some(no)).await;
    bench.work(TEST_NOW).await;
    let now = desk.now(standing.id).await;
    let not_wanted = Some(Why::Waits(WaitReason::NotWanted));
    assert_eq!((now.state, now.why), (MessageState::Held, not_wanted));
    assert_eq!(desk.count_taken().await, 0);
    bench.owner_says(owner, Some(StillWanted::Yes)).await;
    bench.work(TEST_NOW).await;
    assert_eq!(desk.now(standing.id).await.state, MessageState::Sent);
}

/// In a group each address gets one message, and the rest waits for a person when too many of the first ones failed.
pub async fn groups(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let in_group = async |contact, number: u64, of: u64| {
        let text = format!("News {number}");
        let mut message = desk.message(contact, PurposeKind::Marketing, &text).await;
        message.group = Some(group(of));
        message
    };
    let ines = desk.person("ines@example.com").await;
    let first = desk.queue(in_group(ines, 1000, 1).await).await;
    let second = in_group(ines, 1001, 1).await;
    let queued = desk.try_queue(vec![second.clone()]).await.expect("queued");
    assert_eq!((queued[0].was_there, queued[0].standing.id), (true, first));
    bench.service_does(ServiceDoes::Refuses).await;
    bench.work(TEST_NOW).await;
    assert_eq!(desk.now(first).await.state, MessageState::Failed);
    let queued = desk.try_queue(vec![second]).await.expect("queued");
    assert!(!queued[0].was_there, "nothing of the first one arrived");
    bench.work(TEST_NOW).await;

    let mut ids = Vec::new();
    for number in 0..23 {
        let contact = desk.person(&format!("news-{number}@example.com")).await;
        ids.push(desk.queue(in_group(contact, number, 2).await).await);
        if number < 2 {
            bench.service_does(ServiceDoes::Refuses).await;
        }
    }
    bench.work(TEST_NOW).await;
    let held = desk.now(ids[20]).await;
    let group_held = Some(Why::Waits(WaitReason::GroupHeld));
    assert_eq!((held.state, held.why), (MessageState::Held, group_held));
    assert_eq!(desk.now(ids[19]).await.state, MessageState::Sent);
    bench.work(TEST_NOW).await;
    assert_eq!(
        desk.now(ids[22]).await.why,
        group_held,
        "until a person looked"
    );
    let released = desk.pause(MessagesOf::Group(group(2)), false).await;
    assert_eq!(released, 3);
    bench.work(TEST_NOW).await;
    assert_eq!(desk.now(ids[22]).await.state, MessageState::Sent);
}

/// What has not left can be stopped, paused and let go on.
pub async fn stopping(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person("ines@example.com").await;
    let record = |number| MessagesOf::Records(vec![test_record(number)]);
    let id = desk
        .queue(desk.message(ines, PurposeKind::Marketing, "One").await)
        .await;
    let transaction = bench.begin(desk.acme.id).await;
    let asked = desk.stop_of(record(1));
    let stopped = desk.send.stop(&desk.call, &transaction, asked).await;
    assert_eq!(stopped.expect("an answer").messages, 1);
    bench.undo(transaction).await;
    assert_eq!(desk.now(id).await.state, MessageState::Waiting, "undone");

    assert_eq!(desk.pause(record(1), true).await, 1);
    let later = desk.message(ines, PurposeKind::Marketing, "Two").await;
    let later = desk.sent_now(later).await;
    let paused = Some(Why::Waits(WaitReason::PausedWithItsRecord));
    assert_eq!(later.why, paused, "queued while its record is paused");
    assert_eq!(desk.now(id).await.why, paused);
    assert_eq!(desk.count_taken().await, 0);
    assert_eq!(desk.pause(record(1), false).await, 2);

    let transaction = bench.begin(desk.acme.id).await;
    let asked = desk.stop_of(MessagesOf::Contact(ines));
    let stopped = desk.send.stop(&desk.call, &transaction, asked).await;
    bench.keep(transaction).await;
    assert_eq!(stopped.expect("an answer").messages, 2);
    bench.work(TEST_NOW).await;
    assert_eq!(desk.count_taken().await, 0);
    let ended = desk.now(id).await;
    let expected = (MessageState::Stopped, Some(Why::NotSent(NotSent::Stopped)));
    assert_eq!((ended.state, ended.why), expected);

    let goes = desk.message(ines, PurposeKind::Marketing, "Three").await;
    let gone = desk.sent_now(goes).await;
    let transaction = bench.begin(desk.acme.id).await;
    let asked = desk.stop_of(record(1));
    let stopped = desk.send.stop(&desk.call, &transaction, asked).await;
    bench.keep(transaction).await;
    assert_eq!(
        stopped.expect("an answer").messages,
        0,
        "nothing calls it back"
    );
    assert_eq!(desk.now(gone.id).await.state, MessageState::Sent);
}

/// Whoever comes on the list while a message waits gets nothing more, and whoever put them there learns how many it were.
pub async fn blocked_while_it_waits(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person("ines@example.com").await;
    let mut waits = Vec::new();
    for kind in KINDS {
        let text = format!("{kind:?}");
        waits.push(desk.queue(desk.message(ines, kind, &text).await).await);
    }
    let stopped = desk.put_on_the_list(ines, EntryReason::Complaint).await;
    assert_eq!(stopped, 3);
    let mut states = Vec::new();
    for id in waits {
        states.push(desk.now(id).await.state);
    }
    let blocked = MessageState::Blocked;
    assert_eq!(states, [MessageState::Waiting, blocked, blocked, blocked]);
}

/// Somebody who was erased gets what they asked for themselves just now, and nothing the project sends again.
pub async fn erased(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person("ines@example.com").await;
    desk.put_on_the_list(ines, EntryReason::Erased).await;
    let (confirm, request) = (ServiceReason::ConfirmSignUp, ServiceReason::AccessRequest);
    let cases = [
        (confirm, Some(Duration::ZERO), MessageState::Sent),
        (confirm, None, MessageState::Blocked),
        (confirm, Some(Duration::hours(2)), MessageState::Blocked),
        (request, Some(Duration::days(3)), MessageState::Sent),
        (request, None, MessageState::Blocked),
        (
            ServiceReason::SignUpAnswer,
            Some(Duration::ZERO),
            MessageState::Blocked,
        ),
    ];
    for (number, (reason, ago, expected)) in cases.into_iter().enumerate() {
        let text = format!("Asked {number}");
        let mut message = desk.message(ines, PurposeKind::Service, &text).await;
        let asked_at = ago.map(|ago| TEST_NOW - ago);
        message.purpose = Purpose::Service { reason, asked_at };
        let standing = desk.sent_now(message).await;
        assert_eq!(standing.state, expected, "{reason:?}, asked {ago:?} ago");
    }
}

/// After a lost answer nothing goes twice, but for the mail that says so.
pub async fn lost_answers(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person("ines@example.com").await;
    bench.service_does(ServiceDoes::LosesTheAnswer).await;
    let message = desk.message(ines, PurposeKind::Marketing, "Hello").await;
    let lost = desk.sent_now(message).await;
    let unknown = (MessageState::Unknown, Some(Why::NotSent(NotSent::Unknown)));
    assert_eq!((lost.state, lost.why), unknown);
    bench.work(TEST_NOW + Duration::DAY).await;
    assert_eq!(desk.count_taken().await, 1, "it never goes again");

    bench.service_does(ServiceDoes::LosesTheAnswer).await;
    let mut confirm = desk.message(ines, PurposeKind::Service, "Confirm").await;
    confirm.after_lost_answer = AfterLostAnswer::SendAgain;
    let standing = desk.sent_now(confirm).await;
    assert_eq!(standing.state, MessageState::Sent);
    let numbers = desk.numbers(standing.id).await;
    assert_eq!(numbers.len(), 2);
    assert_eq!(numbers[0], numbers[1], "a mail program shows it once");
}

/// What a sender had in hand when it died is a lost answer like any other: nobody knows, and it never goes again.
pub async fn dead_with_a_mail_in_hand(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person("ines@example.com").await;
    bench.service_does(ServiceDoes::OutlivesTheSender).await;
    let news = desk.message(ines, PurposeKind::Marketing, "Hello").await;
    let in_hand = desk.sent_now(news).await;
    assert_eq!((in_hand.state, in_hand.why), (MessageState::Sending, None));
    for days in 1..=3 {
        bench.work(TEST_NOW + Duration::days(days)).await;
        let standing = desk.now(in_hand.id).await;
        let unknown = (MessageState::Unknown, Some(Why::NotSent(NotSent::Unknown)));
        assert_eq!((standing.state, standing.why), unknown, "day {days}");
        let numbers = desk.numbers(in_hand.id).await;
        assert_eq!(numbers.len(), 1, "it never goes again, day {days}");
    }

    bench.service_does(ServiceDoes::OutlivesTheSender).await;
    let mut confirm = desk.message(ines, PurposeKind::Service, "Confirm").await;
    confirm.after_lost_answer = AfterLostAnswer::SendAgain;
    let id = desk.queue(confirm).await;
    for days in 4..=6 {
        bench.work(TEST_NOW + Duration::days(days)).await;
    }
    assert_eq!(desk.now(id).await.state, MessageState::Sent);
    let numbers = desk.numbers(id).await;
    assert_eq!(numbers.len(), 2, "once more, and never a third time");
    assert_eq!(numbers[0], numbers[1], "a mail program shows it once");
}

/// A message has a time from which and until which it goes.
pub async fn times(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person("ines@example.com").await;
    let hour = |count: i64| Some(TEST_NOW + Duration::hours(count));
    let mut later = desk.message(ines, PurposeKind::Marketing, "Later").await;
    (later.not_before, later.not_after) = (hour(1), hour(3));
    let mut late = desk.message(ines, PurposeKind::Marketing, "Late").await;
    (late.not_before, late.not_after) = (hour(1), hour(2));
    let late = desk.queue(late).await;
    bench
        .set_sender(
            desk.sender.id,
            SenderState::Paused,
            Some(PauseReason::ByHand),
        )
        .await;
    let later = desk.sent_now(later).await;
    let not_yet = Some(Why::Waits(WaitReason::NotYet));
    assert_eq!((later.why, later.until), (not_yet, hour(1)));
    bench
        .work(TEST_NOW + Duration::hours(2) + Duration::MINUTE)
        .await;
    let ended = desk.now(late).await;
    assert_eq!(ended.why, Some(Why::NotSent(NotSent::WaitedTooLong)));
    bench
        .set_sender(desk.sender.id, SenderState::Open, None)
        .await;
    bench
        .work(TEST_NOW + Duration::hours(2) + Duration::MINUTE)
        .await;
    assert_eq!(desk.now(later.id).await.state, MessageState::Sent);
}

/// A mail is found by its number and by its id, once it left. What the inbox gets of it is what the team may read.
pub async fn finding(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person("ines@example.com").await;
    let mut confirm = desk.message(ines, PurposeKind::Service, "Confirm").await;
    let mut parts = confirm.message.parts().clone();
    let address = "https://app.example.com/confirm?token=made-up".to_owned();
    let goes_to = GoesTo::LetsIn { address };
    parts.links.push(NumberedLink { goes_to });
    let number = u16::try_from(parts.links.len()).expect("a few links");
    parts.text.push(Part::Link(number));
    let subject = parts.subject.clone();
    confirm.message = FinishedMessage::from_parts(parts).expect("a message");
    let gone = desk.sent_now(confirm).await;
    let waits = desk.message(ines, PurposeKind::Marketing, "Later").await;
    let waits = desk.queue(waits).await;
    let strange = MessageId::new("somebody", "example.org").expect("a number");
    let asked = [
        WhichMail::Number(strange),
        WhichMail::Number(gone.number.clone().expect("a number")),
        WhichMail::Message(waits),
        WhichMail::Message(gone.id),
        WhichMail::Message(SentMessageId(CountedIds::nth(0xF_FFFF))),
    ];
    let found = desk.find(&desk.call, &asked).await;
    assert_eq!(found.len(), asked.len(), "an answer for each");
    for (index, told) in [(0, "strange"), (2, "it did not leave"), (4, "no message")] {
        assert_eq!(found[index], FoundMail::NotOurs, "{told}");
    }
    assert_eq!(found[1], found[3], "by its number and by its id");
    let one = found[1].ours().expect("a mail of ours");
    assert_eq!((one.contact, one.mail.id), (Some(ines), gone.id));
    assert_eq!((one.project, &one.record), (desk.boats, &test_record(1)));
    assert_eq!(
        (one.purpose, &one.subject),
        (PurposeKind::Service, &subject)
    );
    assert_eq!(one.mail.number, gone.number);
    let text = one.text.as_deref().expect("it is kept");
    assert_ne!(text.trim(), "");
    assert!(!text.contains("made-up"), "nobody else acts as the person");
    let [_, birch] = two_workspaces();
    let theirs = desk.find(&call_in(&birch), &asked).await;
    assert_eq!(theirs, vec![FoundMail::NotOurs; 5], "another workspace");
}

/// An answer can come before the service said which number its mail got. Until then nobody says that a number is not ours, or
/// whoever reads the answers would forget it for good.
pub async fn a_number_that_is_not_known_yet(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person("ines@example.com").await;
    bench.service_does(ServiceDoes::AnswersLater).await;
    let message = desk.message(ines, PurposeKind::Marketing, "Hello").await;
    let in_hand = desk.sent_now(message).await;
    assert_eq!(in_hand.state, MessageState::Sending);
    let number = desk.numbers(in_hand.id).await.remove(0);
    let strange = MessageId::new("somebody", "example.org").expect("a number");
    let asked = [
        WhichMail::Number(number.clone()),
        WhichMail::Number(strange),
        WhichMail::Message(in_hand.id),
    ];
    let found = desk.find(&desk.call, &asked).await;
    let nobody_knows = [FoundMail::NotKnownYet, FoundMail::NotKnownYet];
    assert_eq!(found[..2], nobody_knows, "it can be that mail");
    let one = found[2].ours().expect("its id is known");
    assert_eq!(one.mail.id, in_hand.id);
    let [_, birch] = two_workspaces();
    let theirs = desk.find(&call_in(&birch), &asked).await;
    assert_eq!(theirs, vec![FoundMail::NotOurs; 3], "nobody else waits");

    bench.work(TEST_NOW + Duration::HOUR).await;
    assert_eq!(desk.now(in_hand.id).await.state, MessageState::Sent);
    let found = desk.find(&desk.call, &asked).await;
    let one = found[0].ours().expect("now it is said");
    assert_eq!(one.mail.number, Some(number));
    assert_eq!(found[1], FoundMail::NotOurs, "and the other one is not");
    assert_eq!(found[0], found[2]);
}

/// A report that a mail came back counts for its address.
pub async fn coming_back(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person("ines@example.com").await;
    let gone = desk.message(ines, PurposeKind::Marketing, "Hello").await;
    let gone = desk.sent_now(gone).await;
    let number = gone.number.clone().expect("a number");
    let unknown = MessageId::new("somebody", "example.org").expect("a number");
    let waits = desk.message(ines, PurposeKind::Marketing, "Later").await;
    let waits = desk.queue(waits).await;
    let report = async |number: &MessageId, for_good| {
        let report = NoteReport {
            number: number.clone(),
            address: Address::parse("ines@example.com").expect("an address"),
            for_good,
            code: Some("5.1.1".to_owned()),
            at: TEST_NOW,
        };
        let transaction = bench.begin(desk.acme.id).await;
        let noted = desk.send.note_report(&desk.call, &transaction, report);
        noted.await.expect("an answer");
        bench.keep(transaction).await;
    };
    let on_the_list = async || {
        let asked = AskBlocks {
            project: desk.boats,
            audience: None,
            people: vec![Addressee::Contact(ines)],
        };
        let standing = bench.suppression().ask(&desk.call, asked).await;
        let blocks = standing.expect("an answer").remove(0).blocks;
        blocks.first().map(|block| block.reason)
    };
    report(&unknown, true).await;
    assert_eq!(desk.now(gone.id).await.state, MessageState::Sent);
    report(&number, false).await;
    assert_eq!(desk.now(gone.id).await.state, MessageState::Bounced);
    assert_eq!(on_the_list().await, None, "it did not arrive this time");
    report(&number, true).await;
    assert_eq!(on_the_list().await, Some(BlockReason::HardBounce));
    let blocked = Some(blocked(BlockReason::HardBounce));
    assert_eq!(desk.now(waits).await.why, blocked);

    // Whoever signs up with it waits for a mail that never comes. The part that asks for the mail hears at once why, for the
    // team and never for the public page.
    let mut confirm = desk.message(ines, PurposeKind::Service, "Confirm").await;
    if let Purpose::Service { asked_at, .. } = &mut confirm.purpose {
        *asked_at = Some(TEST_NOW);
    }
    let queued = desk.try_queue(vec![confirm]).await.expect("no refusal");
    let standing = &queued[0].standing;
    assert_eq!(
        (standing.state, standing.why),
        (MessageState::Blocked, blocked)
    );
    let sentence = BlockReason::HardBounce.sentence();
    assert_eq!(standing.sentence.as_deref(), Some(sentence));
}

/// Whether somebody may be written to is one of four answers, each with what shows it.
pub async fn may(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ask = async |contacts: &[ContactId], purpose| {
        let asked = AskMay {
            project: desk.boats,
            contacts: contacts.to_vec(),
            audience: Some(NEWS),
            purpose,
            sender: Some(desk.sender.id),
        };
        desk.send.may(&desk.call, asked).await.expect("an answer")
    };
    let ines = desk.person("ines@example.com").await;
    let tom = desk.person("tom@example.com").await;
    let ada = desk.person("ada@example.com").await;
    let news = desk.message(ines, PurposeKind::Marketing, "Hello").await;
    let answers = ask(&[tom, ines], PurposeKind::Marketing).await;
    let no_proof = [(Level::Project, BlockReason::NoProof)];
    assert_eq!(refused(&answers[0]), no_proof);
    assert_eq!(
        answers[1],
        MayWrite::Subscribed(desk.letters(ines).consent())
    );
    assert_eq!(news.purpose.kind(), PurposeKind::Marketing);

    desk.message(tom, PurposeKind::Outreach, "Hello").await;
    let customer = desk.letters(ada).source_of(Basis::Customer);
    let approval = desk.letters(ada).approval("Hello");
    let proof = customer.clone();
    bench.stand_by(&Purpose::Outreach { proof, approval }).await;
    let answers = ask(&[tom, ada], PurposeKind::Outreach).await;
    assert_eq!(answers[0], MayWrite::OneLetter(desk.letters(tom).source()));
    assert_eq!(answers[1], MayWrite::Customer(customer));

    desk.put_on_the_list(tom, EntryReason::NotThisProduct).await;
    let answers = ask(&[tom], PurposeKind::Outreach).await;
    let wants_nothing = [(Level::Project, BlockReason::NotThisProduct)];
    assert_eq!(refused(&answers[0]), wants_nothing);
    assert_eq!(desk.count_taken().await, 0, "a question sends nothing");
}

/// A test goes to the person who acts, also while the sender is not proven, and to nobody else.
pub async fn test_to_myself(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person("ines@example.com").await;
    bench
        .set_sender(desk.sender.id, SenderState::Testing, None)
        .await;
    let test = |text: &str| {
        let message = desk.letters(ines).message(PurposeKind::Service, text);
        NewMessage {
            purpose: Purpose::Service {
                reason: ServiceReason::TestToMyself,
                asked_at: None,
            },
            to: To::WhoActs(Actor::LocalOwner),
            ..message
        }
    };
    let standing = desk.sent_now(test("Test 1")).await;
    assert_eq!(standing.why, Some(blocked(BlockReason::NoAddress)));
    bench
        .confirm_address(Actor::LocalOwner, "ada@acme.example.com")
        .await;
    let standing = desk.sent_now(test("Test 2")).await;
    assert_eq!(standing.state, MessageState::Sent);
    let taken = bench.taken().await;
    assert_eq!(taken[0].to.as_str(), "ada@acme.example.com");
    let news = desk.message(ines, PurposeKind::Marketing, "Hello").await;
    let standing = desk.sent_now(news).await;
    assert_eq!(standing.why, Some(Why::Waits(WaitReason::Testing)));
}

/// A test of a newsletter looks as the newsletter will, with the footer of one. Real service mail never does.
pub async fn test_of_a_newsletter(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person("ines@example.com").await;
    bench
        .confirm_address(Actor::LocalOwner, "ada@acme.example.com")
        .await;
    let as_news = |key: &str, reason, to| NewMessage {
        key: key.to_owned(),
        purpose: Purpose::Service {
            reason,
            asked_at: Some(TEST_NOW),
        },
        to,
        message: finished(PurposeKind::Marketing, "What is new at Acme"),
        ..desk.letters(ines).message(PurposeKind::Service, "News")
    };
    let to_ada = To::WhoActs(Actor::LocalOwner);
    let test = as_news("test", ServiceReason::TestToMyself, to_ada);
    let standing = desk.sent_now(test).await;
    assert_eq!(standing.state, MessageState::Sent);
    let real = as_news("real", ServiceReason::ConfirmSignUp, To::Contact(ines));
    assert_eq!(desk.mistake(real).await, "wrong_message");
    let taken = bench.taken().await;
    let went_to: Vec<&str> = taken.iter().map(|mail| mail.to.as_str()).collect();
    assert_eq!(went_to, ["ada@acme.example.com"]);
}

/// The senders of a project, and what one of them lacks.
pub async fn senders(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let second = bench.add_sender(&desk.acme, desk.boats, "Zoe").await;
    let third = bench.add_sender(&desk.acme, desk.boats, "Bo").await;
    let tents = bench.add_project(&desk.acme).await;
    bench.add_sender(&desk.acme, tents, "Cy").await;
    let service = bench.senders();
    let project = desk.boats;
    let listed = service.list(&desk.call, ListSenders { project }).await;
    let listed = listed.expect("an answer");
    assert_eq!(listed, [desk.sender.clone(), third, second]);
    let ready = async |sender, purpose| {
        let asked = AskReady {
            project,
            sender,
            purpose,
        };
        service.ready(&desk.call, asked).await.expect("an answer")
    };
    let nobody = ready(SenderId(CountedIds::nth(9)), PurposeKind::Service).await;
    assert_eq!(nobody, Err(sender_not_found()));

    let bo = desk.person("bo@example.com").await;
    let letter = desk.message(bo, PurposeKind::Outreach, "Hello").await;
    desk.sent_now(letter).await;
    let own = desk.sender.id;
    let letters = ready(own, PurposeKind::Outreach).await.expect("a sender");
    assert!(letters.is_ready());
    let day = (letters.sent_today, letters.most_a_day);
    assert_eq!(day, (1, letter_pace().letters_a_day));
    let service_mail = ready(own, PurposeKind::Service).await.expect("a sender");
    assert_eq!(service_mail.sent_today, 0, "each kind for itself");

    let paused = Some(PauseReason::Complaints);
    bench.set_sender(own, SenderState::Paused, paused).await;
    let mut are_ready = Vec::new();
    for kind in KINDS {
        let readiness = ready(own, kind).await.expect("a sender");
        assert_eq!(readiness.state, SenderState::Paused);
        are_ready.push(readiness.is_ready());
    }
    assert_eq!(are_ready, [true, false, false, true]);
}

/// A sender says in which time zone it counts, and whether anybody will know what became of its mails.
pub async fn what_a_sender_measures(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let second = bench.add_sender(&desk.acme, desk.boats, "Bo").await;
    let service = bench.senders();
    let project = desk.boats;
    for (reports, clicks) in [(true, false), (false, true), (false, false)] {
        let measures = Measures { reports, clicks };
        bench
            .count_in(desk.sender.id, "Pacific/Auckland", measures)
            .await;
        let listed = service.list(&desk.call, ListSenders { project }).await;
        let expected = Sender {
            time_zone: "Pacific/Auckland".to_owned(),
            measures,
            ..desk.sender.clone()
        };
        assert_eq!(listed.expect("an answer"), [expected, second.clone()]);
    }
}

/// In which hours people react is said from 50 clicks and answers of 90 days on, for one sender of the project.
pub async fn good_hours(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let second = bench.add_sender(&desk.acme, desk.boats, "Bo").await;
    let (service, own) = (bench.senders(), desk.sender.id);
    let measures = Measures {
        reports: true,
        clicks: true,
    };
    for sender in [own, second.id] {
        bench.count_in(sender, "UTC", measures).await;
    }
    let hours = async |sender| {
        let asked = AskGoodHours {
            project: desk.boats,
            sender,
        };
        let hours = service.good_hours(&desk.call, asked).await;
        hours.expect("an answer")
    };
    let [_, birch] = two_workspaces();
    let (tents, theirs) = (
        bench.add_project(&desk.acme).await,
        bench.add_project(&birch).await,
    );
    let others = [
        SenderId(CountedIds::nth(9)),
        bench.add_sender(&desk.acme, tents, "Cy").await.id,
        bench.add_sender(&birch, theirs, "Dan").await.id,
    ];
    for other in others {
        assert_eq!(hours(other).await, Err(sender_not_found()));
    }

    // Two Tuesdays, at 9 and at 10, and a Friday at 16. The first Tuesday is almost 90 days ago.
    let early = TEST_NOW - Duration::days(83);
    let tuesday = TEST_NOW - Duration::days(6) + Duration::HOUR;
    let friday = TEST_NOW - Duration::days(3) + Duration::hours(7);
    bench.react(own, early, 25).await;
    bench.react(own, tuesday, 14).await;
    bench.react(own, friday, 10).await;
    bench.react(second.id, friday, 1).await;
    let too_old = TEST_NOW - Duration::days(DAYS_OF_REACTIONS + 1);
    bench.react(own, too_old, 100).await;
    let few = hours(own).await.expect("hours");
    assert_eq!((few.reactions, few.needed), (49, REACTIONS_NEEDED));
    assert_eq!(few.best, None, "49 are too few");

    bench.react(own, friday, 1).await;
    let enough = hours(own).await.expect("hours");
    let tuesdays = GoodHour {
        weekday: 2,
        from: 9,
        until: 11,
        reactions: 39,
    };
    assert_eq!((enough.reactions, enough.best), (50, Some(tuesdays)));
    let others = hours(second.id).await.expect("hours");
    assert_eq!(others.reactions, 1, "each sender for itself");
}

/// What a sender may still send on the next days, for the day on which the last mail of many goes.
pub async fn coming(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let (service, own) = (bench.senders(), desk.sender.id);
    let coming = async |sender, purpose, days| {
        let asked = AskComing {
            project: desk.boats,
            sender,
            purpose,
            days,
        };
        service.coming(&desk.call, asked).await.expect("an answer")
    };
    let nobody = coming(SenderId(CountedIds::nth(9)), PurposeKind::Service, 3).await;
    assert_eq!(nobody, Err(sender_not_found()));

    let most = letter_pace().letters_a_day;
    let days = |today: u32| -> Vec<ComingDay> {
        let dates = successors(Some(TEST_NOW.date()), |day| day.next_day());
        let each = dates.zip([today, most, most]);
        each.map(|(on, places)| ComingDay { on, places }).collect()
    };
    let letters = async || coming(own, PurposeKind::Outreach, 3).await.expect("days");
    assert_eq!(letters().await, days(most));
    let bo = desk.person("bo@example.com").await;
    let letter = desk.message(bo, PurposeKind::Outreach, "Hello").await;
    desk.sent_now(letter).await;
    assert_eq!(letters().await, days(most - 1), "one went");
    let cy = desk.person("cy@example.com").await;
    let letter = desk.message(cy, PurposeKind::Outreach, "Hello Cy").await;
    desk.queue(letter).await;
    assert_eq!(letters().await, days(most - 2), "one more waits");

    let ready = AskReady {
        project: desk.boats,
        sender: own,
        purpose: PurposeKind::Service,
    };
    let ready = service.ready(&desk.call, ready).await.expect("an answer");
    let most_a_day = ready.expect("a sender").most_a_day;
    let today = coming(own, PurposeKind::Service, 0).await.expect("today");
    let places: Vec<u32> = today.iter().map(|day| day.places).collect();
    assert_eq!(places, [most_a_day], "each kind for itself");
    let far = coming(own, PurposeKind::Service, u16::MAX).await;
    let far = far.expect("days").len();
    assert_eq!(far, usize::from(MAX_DAYS_AHEAD));

    let paused = Some(PauseReason::Complaints);
    bench.set_sender(own, SenderState::Paused, paused).await;
    assert_eq!(letters().await, [] as [ComingDay; 0], "nobody knows");
}

/// Nobody reads or changes a message of another project or workspace, and a workspace has room for so many.
pub async fn apart(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.person("ines@example.com").await;
    let hello = desk.message(ines, PurposeKind::Marketing, "Hello").await;
    let id = desk.queue(hello).await;
    let tents = bench.add_project(&desk.acme).await;
    let [_, birch] = two_workspaces();
    let other_call = call_in(&birch);
    for (call, project) in [(&desk.call, tents), (&other_call, desk.boats)] {
        let messages = vec![id];
        let read = desk.send.read(call, ReadMessages { project, messages });
        let read = read.await.expect("an answer");
        assert_eq!(read, [] as [MessageStanding; 0]);
        let stop = StopMessages {
            project,
            ..desk.stop_of(MessagesOf::Records(vec![test_record(1)]))
        };
        let transaction = bench.begin(birch.id).await;
        let stopped = desk.send.stop(call, &transaction, stop).await;
        bench.keep(transaction).await;
        assert_eq!(stopped.expect("an answer").messages, 0);
    }
    bench.let_wait(1).await;
    let more = desk.message(ines, PurposeKind::Marketing, "More").await;
    assert_eq!(
        desk.try_queue(vec![more.clone()]).await,
        Err(too_many_waiting())
    );
    bench.work(TEST_NOW).await;
    assert!(desk.try_queue(vec![more]).await.is_ok());
}
