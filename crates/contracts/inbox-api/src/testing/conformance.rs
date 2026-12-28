// SPDX-License-Identifier: Apache-2.0
//! What every implementation of this contract holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn an_answer_gives_the_right_to_write_back() {
//!     conformance::the_right_to_answer(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, without a conversation.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_connections_api::AccountId;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::RecordRef;
use ever_pinler_mail_api::{Address, MessageId};
use ever_pinler_mailbox_api::{
    AutomaticKind, Content, DeliveryReport, Head, IncomingMail, MailKey, MailText, SenderProof,
};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, Transactions, call_in, two_workspaces};
use time::{Duration, OffsetDateTime};

use crate::{
    AddMessage, AddedMessage, AnswerClass, Answers, AnswersAbout, AskAnswers, AskCoverage,
    AskMessages, AskReplyAddresses, AskReplyProof, Conversation, ConversationId, ConversationKind,
    ConversationState, Coverage, Direction, GroupId, InboxThreads, MAX_CONVERSATIONS, MAX_PAGE,
    MAX_PROOFS, Measured, MessagePage, NoReply, NotMeasured, OpenConversation, ReadConversations,
    ReadSpan, ReplyProof, SenderId, SentMail, SentMessageId, Sorted, StartFrom, Started, StillHold,
    TakeIn, TakenIn, ThreadMessage, ThreadMessageId, WhichConversations, conversation_not_found,
    never_again, nothing_to_answer, unknown_person,
};

const SPRING: GroupId = GroupId(CountedIds::nth(0x640_0001));

/// What a suite needs of the thing it tests: its service, and what stands around it.
#[async_trait]
pub trait Bench: Transactions {
    /// The service.
    fn inbox(&self) -> Arc<dyn InboxThreads>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Makes a person known in a project, by the address they write from.
    async fn add_person(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        address: &str,
    ) -> ContactId;

    /// Makes a sender. With a span the answers to it were read in this time, through an account that lets signed addresses
    /// through. Without one nobody ever read them.
    async fn add_sender(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        read: Option<ReadSpan>,
    ) -> SenderId;

    /// The account of a mail service that hands its mails to this workspace. It is read for the projects that have a sender
    /// whose answers are read.
    async fn account(&self, workspace: &Workspace) -> AccountId;

    /// Somebody pauses this account.
    async fn stop_reading(&self, workspace: &Workspace, account: AccountId);

    /// Erases a person in the whole workspace, as whoever keeps the people does it first. What the inbox holds about them
    /// still stands.
    async fn erase_person(&self, workspace: &Workspace, contact: ContactId);

    /// Sorts an answer. When it is sure, a person does it.
    async fn sort(&self, workspace: &Workspace, message: ThreadMessageId, sorted: Sorted);
}

/// Two projects of Acme, a person and a sender whose answers are read.
struct Desk<'a, B> {
    bench: &'a B,
    inbox: Arc<dyn InboxThreads>,
    acme: Workspace,
    boats: ProjectId,
    tents: ProjectId,
    ada: ContactId,
    sender: SenderId,
    account: AccountId,
    call: Call,
}

/// A day of reading that ended a minute ago.
fn span() -> ReadSpan {
    ReadSpan {
        since: TEST_NOW - Duration::DAY,
        until: TEST_NOW - Duration::MINUTE,
    }
}

fn record(kind: &'static str, number: u64) -> RecordRef {
    let (module, kind) = (
        ModuleId::from_static("emails"),
        RecordKind::from_static(kind),
    );
    RecordRef::new(module, kind, CountedIds::nth(0x3EC_0000 + number))
}

fn letter(number: u64) -> RecordRef {
    record("email", number)
}

/// This many minutes after the test began.
fn minute(count: i64) -> OffsetDateTime {
    TEST_NOW + Duration::minutes(count)
}

fn number(count: u64) -> MessageId {
    MessageId::new(&format!("letter-{count}"), "example.com").expect("a number")
}

fn address(text: &str) -> Address {
    Address::parse(text).expect("an address")
}

const fn sent_id(count: u64) -> SentMessageId {
    SentMessageId(CountedIds::nth(0x5E4_0000 + count))
}

const fn sure(class: AnswerClass) -> Sorted {
    Sorted { class, sure: true }
}

/// A mail of a person that says something and names nothing.
fn mail(from: &str, at: OffsetDateTime) -> IncomingMail {
    let text = MailText {
        subject: "Re: Spring".to_owned(),
        text: Some("Tell me more.".to_owned()),
        ..MailText::default()
    };
    IncomingMail {
        head: Head {
            key: MailKey::new("a-mail").expect("a key"),
            number: None,
            answers: Vec::new(),
            from: Some(address(from)),
            recipients: vec![address("hello@example.com")],
            at,
            automatic: None,
            sender_proof: SenderProof::NotSaid,
        },
        content: Content::Text(text),
    }
}

/// An answer that names the mail with this number.
fn answer(count: u64, at: OffsetDateTime) -> IncomingMail {
    let mut mail = mail("ada@example.com", at);
    mail.head.answers = vec![number(count)];
    mail
}

/// The same mail, and the server that took it in says that its sender is genuine.
fn proven(mut mail: IncomingMail) -> IncomingMail {
    mail.head.sender_proof = SenderProof::Proven;
    mail
}

/// A server writes back about the mail with this number.
fn report(count: u64, at: OffsetDateTime) -> IncomingMail {
    let mut mail = mail("postmaster@example.com", at);
    mail.head.automatic = Some(AutomaticKind::DeliveryReport);
    mail.content = Content::Report(DeliveryReport {
        returned: Some(number(count)),
        addresses: Vec::new(),
    });
    mail
}

impl<'a, B: Bench> Desk<'a, B> {
    async fn new(bench: &'a B) -> Self {
        let [acme, _] = two_workspaces();
        let boats = bench.add_project(&acme).await;
        Self {
            bench,
            inbox: bench.inbox(),
            boats,
            tents: bench.add_project(&acme).await,
            ada: bench.add_person(&acme, boats, "ada@example.com").await,
            sender: bench.add_sender(&acme, boats, Some(span())).await,
            account: bench.account(&acme).await,
            call: call_in(&acme),
            acme,
        }
    }

    /// The mail with this number, which went out as many minutes after the test began.
    fn mail_out(&self, count: u64) -> SentMail {
        SentMail {
            id: sent_id(count),
            number: Some(number(count)),
            sender: self.sender,
            group: None,
            version: None,
            at: minute(i64::try_from(count).expect("a small number")),
        }
    }

    fn opening(&self, contact: ContactId, record: RecordRef, sent: SentMail) -> OpenConversation {
        OpenConversation {
            project: self.boats,
            contact,
            record,
            title: "Spring".to_owned(),
            sent,
            text: Some("Spring is here.".to_owned()),
        }
    }

    async fn try_open(&self, asked: OpenConversation) -> Result<Conversation, Problem> {
        let transaction = self.bench.begin(self.acme.id).await;
        let opened = self.inbox.open(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        opened.expect("an answer")
    }

    /// The conversation with Ada about a letter that went out as the mail with this number.
    async fn letter_to_ada(&self, count: u64) -> Conversation {
        let sent = self.mail_out(count);
        let opened = self.try_open(self.opening(self.ada, letter(count), sent));
        opened.await.expect("a conversation")
    }

    async fn try_add(&self, asked: AddMessage) -> Answer<Result<ThreadMessage, Problem>> {
        let transaction = self.bench.begin(self.acme.id).await;
        let added = self.inbox.add(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        added
    }

    /// What Ada said by telephone at this minute, noted under this key.
    fn note(&self, conversation: ConversationId, key: &str, at: i64) -> AddMessage {
        AddMessage {
            key: key.to_owned(),
            project: self.boats,
            conversation,
            message: AddedMessage::Theirs {
                text: "She would like to see one.".to_owned(),
                at: minute(at),
                noted_by: Actor::LocalOwner,
            },
        }
    }

    async fn says(&self, conversation: ConversationId, key: &str, at: i64) -> ThreadMessageId {
        let added = self.try_add(self.note(conversation, key, at)).await;
        added.expect("an answer").expect("a message").id
    }

    /// Ada answers the mail with this number from her own address, and her server says so.
    async fn writes(
        &self,
        conversation: ConversationId,
        count: u64,
        at: OffsetDateTime,
    ) -> ThreadMessageId {
        let key = format!("ada-{at}");
        let taken = self.takes(&key, proven(answer(count, at))).await;
        assert_eq!(taken, TakenIn::Taken);
        let messages = self.messages(conversation).await;
        let written = messages.iter().find(|one| one.at == at);
        written.expect("her answer").id
    }

    async fn sort(&self, message: ThreadMessageId, sorted: Sorted) {
        self.bench.sort(&self.acme, message, sorted).await;
    }

    async fn find(&self, project: ProjectId, which: WhichConversations) -> Vec<Conversation> {
        let asked = ReadConversations { project, which };
        let found = self.inbox.read(&self.call, asked).await;
        found.expect("an answer")
    }

    async fn now(&self, id: ConversationId) -> Conversation {
        let which = WhichConversations::These(vec![id]);
        let mut found = self.find(self.boats, which).await;
        assert_eq!(found.len(), 1, "the conversation is there");
        found.remove(0)
    }

    async fn page(
        &self,
        conversation: ConversationId,
        after: Option<ThreadMessageId>,
        limit: u16,
    ) -> Answer<Result<MessagePage, Problem>> {
        let asked = AskMessages {
            project: self.boats,
            conversation,
            after,
            limit,
        };
        self.inbox.messages(&self.call, asked).await
    }

    async fn messages(&self, conversation: ConversationId) -> Vec<ThreadMessage> {
        let page = self.page(conversation, None, MAX_PAGE).await;
        page.expect("an answer").expect("a page").messages
    }

    async fn proof(&self, conversation: ConversationId) -> Result<ReplyProof, Problem> {
        let asked = AskReplyProof {
            project: self.boats,
            conversation,
        };
        let proof = self.inbox.reply_proof(&self.call, asked).await;
        proof.expect("an answer")
    }

    async fn ended(&self, proofs: Vec<ReplyProof>) -> Vec<Option<NoReply>> {
        let asked = StillHold { proofs };
        let ended = self.inbox.still_holds(&self.call, asked).await;
        ended.expect("an answer")
    }

    async fn takes(&self, key: &str, mail: IncomingMail) -> TakenIn {
        let asked = TakeIn {
            key: key.to_owned(),
            account: self.account,
            mail,
        };
        let taken = self.inbox.take_in(&self.call, asked).await;
        taken.expect("an answer")
    }

    async fn count(&self, about: Vec<AnswersAbout>) -> Vec<Answers> {
        let asked = AskAnswers {
            project: self.boats,
            about: about.clone(),
        };
        let found = self.inbox.answers(&self.call, asked).await;
        let found = found.expect("an answer");
        let named: Vec<AnswersAbout> = found.iter().map(|one| one.about.clone()).collect();
        assert_eq!(named, about, "one answer for each, in their order");
        found
    }

    async fn count_one(&self, about: AnswersAbout) -> Answers {
        self.count(vec![about]).await.remove(0)
    }

    async fn reply_addresses(
        &self,
        sender: SenderId,
        messages: Vec<SentMessageId>,
    ) -> Vec<Option<Address>> {
        let asked = AskReplyAddresses {
            project: self.boats,
            sender,
            messages,
        };
        let found = self.inbox.reply_addresses(&self.call, asked).await;
        found.expect("an answer")
    }

    async fn start(&self, asked: StartFrom) -> Answer<Result<Started, Problem>> {
        let transaction = self.bench.begin(self.acme.id).await;
        let started = self.inbox.start_from(&self.call, &transaction, asked).await;
        self.bench.keep(transaction).await;
        started
    }
}

/// One record and one person have one conversation, and each mail about it is in there once.
pub async fn one_conversation(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let first = desk.letter_to_ada(1).await;
    assert_eq!(first.kind, ConversationKind::Mail);
    assert_eq!(first.state, ConversationState::Theirs, "we wrote last");
    assert_eq!((&*first.title, first.contact), ("Spring", desk.ada));
    assert_eq!((first.waits_since, first.last_word.clone()), (None, None));

    assert_eq!(desk.letter_to_ada(1).await.id, first.id, "the same mail");
    let second = desk.opening(desk.ada, letter(1), desk.mail_out(5));
    let reminded = desk.try_open(second).await.expect("a conversation");
    assert_eq!((reminded.id, reminded.last_at), (first.id, minute(5)));
    let messages = desk.messages(first.id).await;
    let sent: Vec<_> = messages.iter().map(|one| one.sent).collect();
    assert_eq!(sent, [Some(sent_id(1)), Some(sent_id(5))], "each mail once");
    assert_eq!(messages[0].direction, Direction::Ours);
    assert_eq!(messages[0].text.as_deref(), Some("Spring is here."));

    let other_letter = desk.letter_to_ada(2).await;
    assert_ne!(other_letter.id, first.id, "another record");
    let bo = bench.add_person(&desk.acme, desk.boats, "bo@example.com");
    let bo = bo.await;
    let to_bo = desk.opening(bo, letter(1), desk.mail_out(3));
    let to_bo = desk.try_open(to_bo).await.expect("a conversation");
    assert_ne!(to_bo.id, first.id, "another person");

    let mut untitled = desk.opening(bo, letter(9), desk.mail_out(9));
    "Two\nlines".clone_into(&mut untitled.title);
    let refused = desk.try_open(untitled).await.expect_err("a refusal");
    assert_eq!(refused.code, "validation_failed");
    assert_eq!(refused.message, "Check the message.");
    assert_eq!(refused.errors[0].path, "title");
    let about = WhichConversations::About(letter(9));
    assert_eq!(desk.find(desk.boats, about).await, []);
}

/// A message is added once for each key, and it says whose turn it is.
pub async fn adding(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let id = desk.letter_to_ada(1).await.id;
    let note = desk.note(id, "call-1", 10);
    let added = desk.try_add(note.clone()).await.expect("an answer");
    let added = added.expect("a message");
    assert_eq!(added.direction, Direction::Theirs);
    assert_eq!(added.noted_by, Some(Actor::LocalOwner));
    assert_eq!(added.sent, Some(sent_id(1)), "it answers our last mail");
    let waiting = desk.now(id).await;
    assert_eq!(waiting.state, ConversationState::Yours);
    assert_eq!(waiting.waits_since, Some(minute(10)));
    let word = waiting.last_word.expect("a word");
    assert_eq!((word.message, word.at), (added.id, minute(10)));
    desk.says(id, "call-2", 12).await;
    let still = desk.now(id).await.waits_since;
    assert_eq!(still, Some(minute(10)), "since the first that waits");

    let again = desk.try_add(note.clone()).await.expect("an answer");
    assert_eq!(again, Ok(added), "the same key is the same message");
    let other = desk.note(id, "call-1", 11);
    let error = desk.try_add(other).await.expect_err("a mistake");
    assert_eq!(error.code, "key_in_use");
    assert_eq!(desk.messages(id).await.len(), 3);

    let mut ours = desk.note(id, "reply-1", 0);
    ours.message = AddedMessage::Ours {
        sent: desk.mail_out(20),
        text: "Come by on Monday.".to_owned(),
    };
    let ours = desk.try_add(ours).await.expect("an answer");
    assert_eq!(ours.expect("a message").sent, Some(sent_id(20)));
    let answered = desk.now(id).await;
    assert_eq!(answered.state, ConversationState::Theirs);
    assert_eq!((answered.waits_since, answered.last_at), (None, minute(20)));

    let nowhere = ConversationId(CountedIds::nth(0xF_FFFF));
    let lost = desk.try_add(desk.note(nowhere, "call-3", 30)).await;
    assert_eq!(lost.expect("an answer"), Err(conversation_not_found()));
    let mut empty = note;
    "call-4".clone_into(&mut empty.key);
    empty.message = AddedMessage::Theirs {
        text: " ".to_owned(),
        at: minute(31),
        noted_by: Actor::LocalOwner,
    };
    let refused = desk.try_add(empty).await.expect("an answer");
    let errors = refused.expect_err("a refusal").errors;
    assert_eq!(errors[0].path, "message.text");
}

/// Conversations are found by their ids or their record, messages page by page, and never by somebody else.
pub async fn reading(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let old = desk.letter_to_ada(1).await;
    let bo = bench.add_person(&desk.acme, desk.boats, "bo@example.com");
    let to_bo = desk.opening(bo.await, letter(1), desk.mail_out(3));
    let new = desk.try_open(to_bo).await.expect("a conversation");
    let nowhere = ConversationId(CountedIds::nth(0xF_FFFF));

    let these = || WhichConversations::These(vec![old.id, nowhere, new.id]);
    let found = desk.find(desk.boats, these()).await;
    assert_eq!(found, [old.clone(), new.clone()], "in their order");
    let about = || WhichConversations::About(letter(1));
    let found = desk.find(desk.boats, about()).await;
    assert_eq!(found, [new.clone(), old.clone()], "the newest first");
    assert_eq!(desk.find(desk.tents, these()).await, []);
    assert_eq!(desk.find(desk.tents, about()).await, []);
    let birch = call_in(&two_workspaces()[1]);
    let asked = ReadConversations {
        project: desk.boats,
        which: these(),
    };
    let found = desk.inbox.read(&birch, asked).await;
    assert_eq!(found, Ok(Vec::new()), "for another workspace");
    let many = WhichConversations::These(vec![old.id; MAX_CONVERSATIONS + 1]);
    let asked = ReadConversations {
        project: desk.boats,
        which: many,
    };
    let error = desk.inbox.read(&desk.call, asked).await;
    assert_eq!(error.expect_err("a mistake").code, "too_many");

    desk.says(old.id, "late", 30).await;
    desk.says(old.id, "early", 10).await;
    let first = desk.page(old.id, None, 2).await;
    let first = first.expect("an answer").expect("a page");
    let times: Vec<_> = first.messages.iter().map(|one| one.at).collect();
    assert_eq!(times, [minute(1), minute(10)], "the oldest first");
    let rest = desk.page(old.id, first.next, 2).await;
    let rest = rest.expect("an answer").expect("a page");
    assert_eq!(rest.messages.len(), 1);
    assert_eq!((rest.messages[0].at, rest.next), (minute(30), None));
    let lost = desk.page(nowhere, None, 2).await.expect("an answer");
    assert_eq!(lost, Err(conversation_not_found()));
    let error = desk.page(old.id, None, MAX_PAGE + 1).await;
    assert_eq!(error.expect_err("a mistake").code, "too_many");
}

/// Whoever wrote may get an answer, until their last word is "never again".
pub async fn the_right_to_answer(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let id = desk.letter_to_ada(1).await.id;
    let nowhere = ConversationId(CountedIds::nth(0xF_FFFF));
    assert_eq!(desk.proof(nowhere).await, Err(conversation_not_found()));
    assert_eq!(desk.proof(id).await, Err(nothing_to_answer()));

    let word = desk.says(id, "call-1", 10).await;
    let proof = desk.proof(id).await.expect("a proof");
    let named = (proof.project(), proof.conversation());
    assert_eq!(named, (desk.boats, id));
    assert_eq!((proof.contact(), proof.message()), (desk.ada, word));
    assert_eq!(desk.ended(vec![proof.clone()]).await, [None]);

    desk.sort(word, sure(AnswerClass::Interested)).await;
    let sorted = desk.now(id).await.last_word.expect("a word").sorted;
    assert_eq!(sorted, Some(sure(AnswerClass::Interested)));
    assert_eq!(desk.ended(vec![proof.clone()]).await, [None]);

    for is_sure in [false, true] {
        let class = AnswerClass::NeverAgain;
        let never = Sorted {
            class,
            sure: is_sure,
        };
        desk.sort(word, never).await;
        assert_eq!(desk.proof(id).await, Err(never_again()), "{never:?}");
        let ended = desk.ended(vec![proof.clone()]).await;
        assert_eq!(ended, [Some(NoReply::NeverAgain)], "{never:?}");
    }
    let later = desk.writes(id, 1, minute(20)).await;
    let newer = desk.proof(id).await.expect("they wrote again");
    assert_eq!(newer.message(), later);

    let other = desk.letter_to_ada(2).await.id;
    let to_other = desk.says(other, "call-3", 21).await;
    let of_other = desk.proof(other).await.expect("a proof");
    desk.sort(to_other, sure(AnswerClass::NeverAgain)).await;
    let both = || vec![of_other.clone(), newer.clone()];
    let over = Some(NoReply::NeverAgain);
    let ended = desk.ended(both()).await;
    assert_eq!(ended, [over, over], "the older word elsewhere too");
    assert_eq!(desk.proof(id).await, Err(never_again()));
    let newest = desk.writes(id, 1, minute(22)).await;
    let ended = desk.ended(both()).await;
    assert_eq!(ended, [over, None], "they wrote again in one of them");
    let answered = desk.proof(id).await.expect("a proof");
    assert_eq!(answered.message(), newest);
    desk.sort(to_other, sure(AnswerClass::Question)).await;
    assert_eq!(
        desk.ended(both()).await,
        [None, None],
        "it was sorted wrong"
    );

    let birch = call_in(&two_workspaces()[1]);
    let held = |count| StillHold {
        proofs: vec![newer.clone(); count],
    };
    let ended = desk.inbox.still_holds(&birch, held(1)).await;
    assert_eq!(ended, Ok(vec![Some(NoReply::NoConversation)]));
    let error = desk.inbox.still_holds(&desk.call, held(MAX_PROOFS + 1));
    assert_eq!(error.await.expect_err("a mistake").code, "too_many");
}

/// Whoever asked never to hear from us again takes it back with a mail of their own, and nobody else does it for them.
pub async fn taking_it_back(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let id = desk.letter_to_ada(1).await.id;
    let never = desk.writes(id, 1, minute(10)).await;
    let proof = desk.proof(id).await.expect("a proof");
    desk.sort(never, sure(AnswerClass::NeverAgain)).await;

    desk.says(id, "call-1", 11).await;
    let from = |address: &str, at| {
        let mut mail = answer(1, at);
        mail.head.from = Some(self::address(address));
        mail
    };
    let mut away = proven(answer(1, minute(14)));
    away.head.automatic = Some(AutomaticKind::Away);
    for (key, mail) in [
        ("mail-1", answer(1, minute(12))),
        ("mail-2", proven(from("bo@example.com", minute(13)))),
        ("mail-3", away),
    ] {
        assert_eq!(desk.takes(key, mail).await, TakenIn::Taken, "{key}");
    }
    let waiting = desk.now(id).await;
    let word = waiting.last_word.expect("a word");
    assert_eq!(word.at, minute(13), "each of them is read all the same");
    assert_eq!(desk.proof(id).await, Err(never_again()), "none of them is");
    let ended = desk.ended(vec![proof.clone()]).await;
    assert_eq!(ended, [Some(NoReply::NeverAgain)]);
    let form = StartFrom {
        key: "form-1".to_owned(),
        project: desk.boats,
        contact: desk.ada,
        record: record("form", 1),
        title: "Ask for a demo".to_owned(),
        text: "Can you show it to me?".to_owned(),
        language: None,
        at: minute(15),
    };
    let refused = desk.start(form.clone()).await.expect("an answer");
    assert_eq!(refused, Err(never_again()), "anybody fills in a form");

    desk.writes(id, 1, minute(16)).await;
    assert!(desk.proof(id).await.is_ok(), "her own mail");
    assert_eq!(desk.ended(vec![proof]).await, [None]);
    let later = StartFrom {
        at: minute(17),
        ..form
    };
    let started = desk.start(later).await.expect("an answer");
    assert!(started.is_ok(), "a form counts again");
}

/// Somebody who wrote in a form waits for an answer, and may get one.
pub async fn starting_from_a_form(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let asked = StartFrom {
        key: "form-1".to_owned(),
        project: desk.boats,
        contact: desk.ada,
        record: record("form", 1),
        title: "Ask for a demo".to_owned(),
        text: "Can you show it to me?".to_owned(),
        language: None,
        at: minute(1),
    };
    let started = desk.start(asked.clone()).await.expect("an answer");
    let started = started.expect("a conversation");
    let conversation = &started.conversation;
    assert_eq!(conversation.kind, ConversationKind::Form);
    assert_eq!(conversation.state, ConversationState::Yours);
    assert_eq!(conversation.waits_since, Some(minute(1)));
    assert_eq!(started.proof.conversation(), conversation.id);
    assert_eq!(desk.ended(vec![started.proof.clone()]).await, [None]);
    let messages = desk.messages(conversation.id).await;
    assert_eq!(messages[0].text.as_deref(), Some("Can you show it to me?"));
    assert_eq!(messages[0].direction, Direction::Theirs);

    let again = desk.start(asked.clone()).await.expect("an answer");
    assert_eq!(again, Ok(started.clone()), "the same key is the same start");
    let other_text = StartFrom {
        text: "Something else.".to_owned(),
        ..asked.clone()
    };
    let error = desk.start(other_text.clone()).await;
    assert_eq!(error.expect_err("a mistake").code, "key_in_use");
    let second = StartFrom {
        key: "form-2".to_owned(),
        at: minute(5),
        ..other_text
    };
    let second = desk.start(second).await.expect("an answer");
    let second = second.expect("a conversation");
    assert_eq!(second.conversation.id, conversation.id, "the same form");
    assert_eq!(desk.messages(conversation.id).await.len(), 2);

    let silent = StartFrom {
        key: "form-3".to_owned(),
        text: String::new(),
        ..asked
    };
    let refused = desk.start(silent).await.expect("an answer");
    let errors = refused.expect_err("a refusal").errors;
    assert_eq!(errors[0].path, "text");
}

/// An answer finds its conversation by the mail it names, by its signed address, then by who wrote it.
pub async fn taking_in(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let first = desk.letter_to_ada(1).await.id;
    let second = desk.letter_to_ada(2).await.id;
    let count = async |id| desk.messages(id).await.len();

    let mut named = answer(1, minute(10));
    named.head.answers = vec![number(99), number(1), number(2)];
    assert_eq!(desk.takes("mail-1", named.clone()).await, TakenIn::Taken);
    let messages = desk.messages(first).await;
    assert_eq!(messages.len(), 2, "the nearest one that is ours");
    assert_eq!(messages[1].sent, Some(sent_id(1)));
    assert_eq!(messages[1].text.as_deref(), Some("Tell me more."));
    assert_eq!(desk.now(first).await.state, ConversationState::Yours);
    assert_eq!(desk.takes("mail-1", named).await, TakenIn::Taken);
    assert_eq!(count(first).await, 2, "the same key is the same mail");

    let signed = desk.reply_addresses(desk.sender, vec![sent_id(1)]).await;
    let signed = signed[0].clone().expect("a signed address");
    let mut to_signed = mail("ada.at.home@example.com", minute(11));
    to_signed.head.recipients.push(signed);
    assert_eq!(desk.takes("mail-2", to_signed).await, TakenIn::Taken);
    assert_eq!(count(first).await, 3, "by its signed address");
    assert_eq!(count(second).await, 1);

    let mut by_name = mail("ada@example.com", minute(12));
    by_name.head.number = MessageId::new("ada-1", "example.com").ok();
    assert_eq!(desk.takes("mail-3", by_name.clone()).await, TakenIn::Taken);
    let messages = desk.messages(second).await;
    assert_eq!(messages.len(), 2, "the one we wrote in last");
    assert_eq!(messages[1].sent, None, "it names no mail");
    let third = desk.letter_to_ada(3).await.id;
    assert_eq!(desk.takes("other-way-1", by_name).await, TakenIn::Taken);
    assert_eq!(count(third).await, 1, "the same mail came another way");
    let elsewhere = bench.account(&desk.acme).await;
    let asked = TakeIn {
        key: "mail-1".to_owned(),
        account: elsewhere,
        mail: answer(3, minute(12)),
    };
    let taken = desk.inbox.take_in(&desk.call, asked).await;
    assert_eq!(taken, Ok(TakenIn::Taken));
    assert_eq!(count(third).await, 2, "another account, another mail");

    let mut forged = mail("ada@example.com", minute(13));
    forged.head.sender_proof = SenderProof::Forged;
    assert_eq!(desk.takes("mail-4", forged).await, TakenIn::NotOurs);
    let stranger = mail("zoe@example.com", minute(14));
    assert_eq!(desk.takes("mail-5", stranger).await, TakenIn::NotOurs);
    assert_eq!((count(first).await, count(second).await), (3, 2));

    let of_ours = report(1, minute(15));
    assert_eq!(desk.takes("mail-6", of_ours).await, TakenIn::Taken);
    let of_another = report(99, minute(15));
    assert_eq!(desk.takes("mail-7", of_another).await, TakenIn::NotOurs);

    let birch = call_in(&two_workspaces()[1]);
    let theirs = TakeIn {
        key: "mail-8".to_owned(),
        account: desk.account,
        mail: answer(1, minute(16)),
    };
    let taken = desk.inbox.take_in(&birch, theirs).await;
    assert_eq!(taken, Ok(TakenIn::NotOurs), "for another workspace");
}

/// An account hands over the mails of the projects it is read for. A mail for another one is not ours, and nothing of it
/// stays.
pub async fn serving(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let id = desk.letter_to_ada(1).await.id;
    let ada = bench.add_person(&desk.acme, desk.tents, "ada@example.com");
    let ada = ada.await;
    let unread = bench.add_sender(&desk.acme, desk.tents, None).await;
    let sent = SentMail {
        sender: unread,
        ..desk.mail_out(30)
    };
    let opening = OpenConversation {
        project: desk.tents,
        ..desk.opening(ada, letter(30), sent)
    };
    let of_tents = desk.try_open(opening).await.expect("a conversation");

    let mut both = answer(30, minute(40));
    both.head.answers.push(number(1));
    assert_eq!(desk.takes("mail-1", both).await, TakenIn::NotOurs);
    let about = report(30, minute(41));
    assert_eq!(desk.takes("mail-2", about).await, TakenIn::NotOurs);
    let which = WhichConversations::These(vec![of_tents.id]);
    assert_eq!(desk.find(desk.tents, which).await, [of_tents]);

    let hers = answer(1, minute(42));
    assert_eq!(desk.takes("mail-3", hers.clone()).await, TakenIn::Taken);
    bench.stop_reading(&desk.acme, desk.account).await;
    let taken = desk.takes("mail-3", hers).await;
    assert_eq!(taken, TakenIn::Taken, "it is here already");
    for (key, mail) in [
        ("mail-4", answer(1, minute(43))),
        ("mail-5", mail("ada@example.com", minute(44))),
        ("mail-6", report(1, minute(45))),
    ] {
        assert_eq!(desk.takes(key, mail).await, TakenIn::NotOurs, "{key}");
    }
    assert_eq!(desk.messages(id).await.len(), 2);
}

/// Nobody writes with somebody who was erased, and nothing new is kept about them.
pub async fn after_an_erase(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    desk.letter_to_ada(1).await;
    bench.erase_person(&desk.acme, desk.ada).await;

    let opening = desk.opening(desk.ada, letter(2), desk.mail_out(2));
    assert_eq!(desk.try_open(opening).await, Err(unknown_person()));
    let form = StartFrom {
        key: "form-1".to_owned(),
        project: desk.boats,
        contact: desk.ada,
        record: record("form", 1),
        title: "Ask for a demo".to_owned(),
        text: "Can you show it to me?".to_owned(),
        language: None,
        at: minute(3),
    };
    let refused = desk.start(form).await.expect("an answer");
    assert_eq!(refused, Err(unknown_person()));
    let by_name = mail("ada@example.com", minute(4));
    assert_eq!(desk.takes("mail-1", by_name).await, TakenIn::NotOurs);
    for about in [letter(2), record("form", 1)] {
        let about = WhichConversations::About(about);
        assert_eq!(desk.find(desk.boats, about).await, []);
    }
}

/// An automatic answer is kept and marked. It changes no turn and gives no right.
pub async fn automatic_answers(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let id = desk.letter_to_ada(1).await.id;
    let mut away = answer(1, minute(10));
    away.head.automatic = Some(AutomaticKind::Away);
    assert_eq!(desk.takes("mail-1", away).await, TakenIn::Taken);

    let messages = desk.messages(id).await;
    assert_eq!(messages.len(), 2, "it is kept");
    assert_eq!(messages[1].automatic, Some(AutomaticKind::Away));
    let conversation = desk.now(id).await;
    assert_eq!(conversation.state, ConversationState::Theirs);
    assert_eq!(conversation.waits_since, None);
    assert_eq!(conversation.last_word, None, "nobody wrote it");
    assert_eq!(desk.proof(id).await, Err(nothing_to_answer()));
    let counted = desk.count_one(AnswersAbout::Record(letter(1))).await;
    assert_eq!((counted.people, counted.not_sorted), (0, 0));
}

/// A person counts once for each thing that is asked about, with the class of their first answer as it is now.
pub async fn counting(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let version = record("version", 7);
    let names = ["ada", "bo", "cy"];
    let mut conversations = Vec::new();
    for (count, name) in (1..).zip(names) {
        let address = format!("{name}-counted@example.com");
        let person = bench.add_person(&desk.acme, desk.boats, &address);
        let sent = SentMail {
            group: Some(SPRING),
            version: Some(version.clone()),
            ..desk.mail_out(count)
        };
        let opening = desk.opening(person.await, letter(1), sent);
        let opened = desk.try_open(opening).await;
        conversations.push(opened.expect("a conversation").id);
    }
    let conversations: [ConversationId; 3] = conversations.try_into().expect("three of them");
    let [ada, bo, _] = conversations;
    let first = desk.says(ada, "ada-1", 10).await;
    let second = desk.says(ada, "ada-2", 11).await;
    let of_bo = desk.says(bo, "bo-1", 12).await;
    desk.sort(first, sure(AnswerClass::Question)).await;
    desk.sort(second, sure(AnswerClass::Interested)).await;
    let guess = Sorted {
        class: AnswerClass::NotNow,
        sure: false,
    };
    desk.sort(of_bo, guess).await;

    let about = AnswersAbout::Record(letter(1));
    let everything = vec![
        AnswersAbout::Version(version.clone()),
        about.clone(),
        AnswersAbout::Group(SPRING),
    ];
    for counted in desk.count(everything).await {
        assert_eq!((counted.people, counted.not_sorted), (2, 1), "{counted:?}");
        let expected = BTreeMap::from([(AnswerClass::Question, 1)]);
        assert_eq!(counted.classes, expected, "{:?}", counted.about);
        let since = Measured::Since { at: span().since };
        assert_eq!(counted.measured, since);
    }
    desk.sort(first, sure(AnswerClass::NotNow)).await;
    desk.sort(of_bo, sure(AnswerClass::NotNow)).await;
    let counted = desk.count_one(about).await;
    let expected = BTreeMap::from([(AnswerClass::NotNow, 2)]);
    assert_eq!((counted.classes, counted.not_sorted), (expected, 0));

    let nothing = desk.count_one(AnswersAbout::Record(letter(99))).await;
    let expected = Measured::Not(NotMeasured::NothingSent);
    assert_eq!((nothing.people, nothing.measured), (0, expected));
    let unread = bench.add_sender(&desk.acme, desk.boats, None).await;
    let sent = SentMail {
        sender: unread,
        ..desk.mail_out(50)
    };
    let opening = desk.opening(desk.ada, letter(50), sent);
    desk.try_open(opening).await.expect("a conversation");
    let unread = desk.count_one(AnswersAbout::Record(letter(50))).await;
    let expected = Measured::Not(NotMeasured::NobodyReads);
    assert_eq!((unread.people, unread.measured), (0, expected));
}

/// Each sender says when its answers were read, and only one that is read gets signed addresses.
pub async fn coverage(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let unread = bench.add_sender(&desk.acme, desk.boats, None).await;
    let ask = |project, senders| AskCoverage { project, senders };
    let asked = ask(desk.boats, vec![unread, desk.sender]);
    let found = desk.inbox.coverage(&desk.call, asked).await;
    let expected = |read| {
        vec![
            Coverage {
                sender: unread,
                read: None,
            },
            Coverage {
                sender: desk.sender,
                read,
            },
        ]
    };
    assert_eq!(found, Ok(expected(Some(span()))), "in their order");
    let asked = ask(desk.tents, vec![unread, desk.sender]);
    let elsewhere = desk.inbox.coverage(&desk.call, asked).await;
    assert_eq!(elsewhere, Ok(expected(None)), "of another project");

    let two = vec![sent_id(1), sent_id(2)];
    let signed = desk.reply_addresses(desk.sender, two.clone()).await;
    assert_eq!(signed.len(), 2);
    assert!(signed.iter().all(Option::is_some));
    assert_ne!(signed[0], signed[1], "one for each message");
    let again = desk.reply_addresses(desk.sender, two.clone()).await;
    assert_eq!(again, signed, "the same each time");
    let own = desk.reply_addresses(unread, two).await;
    assert_eq!(own, [None, None], "the address of the sender itself");
}

/// What a transaction did is gone when it is undone, and it sees its own changes before.
pub async fn undoing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let transaction = bench.begin(desk.acme.id).await;
    let opening = desk.opening(desk.ada, letter(1), desk.mail_out(1));
    let opened = desk.inbox.open(&desk.call, &transaction, opening).await;
    let id = opened.expect("an answer").expect("a conversation").id;
    let note = desk.note(id, "call-1", 10);
    let added = desk.inbox.add(&desk.call, &transaction, note.clone()).await;
    let added = added.expect("an answer").expect("in the same transaction");
    let again = desk.inbox.add(&desk.call, &transaction, note.clone()).await;
    assert_eq!(again, Ok(Ok(added)), "the same key before it is kept");
    bench.undo(transaction).await;

    let which = WhichConversations::These(vec![id]);
    assert_eq!(desk.find(desk.boats, which).await, []);
    let lost = desk.try_add(note).await.expect("an answer");
    assert_eq!(lost, Err(conversation_not_found()), "the key is free too");
    let reopened = desk.letter_to_ada(1).await;
    assert_eq!(desk.messages(reopened.id).await.len(), 1);
}
