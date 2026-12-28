// SPDX-License-Identifier: Apache-2.0
//! The service on a database, held to the suite of its contract, and what the suite cannot see: calls at the same moment,
//! a mail only `delivery` knows, one nobody knows yet, and that nothing stays of a mail that is not ours.

use std::sync::Arc;

use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_connections_api::AccountId;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Failure;
use ever_pinler_core::id::{ContactId, IdGenerator as _, SystemIds, WorkspaceId};
use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::principal::{Caller, Principal, Workspace};
use ever_pinler_core::record::RecordRef;
use ever_pinler_db::testing::{NamedWorkspaces, ROLES, Role, TestDatabase};
use ever_pinler_db::{Db, TenantTxn};
use ever_pinler_delivery_api::testing::{FakeDelivery, Letters, ServiceDoes, test_record};
use ever_pinler_delivery_api::{DeliverySend, DeliverySenders, ListSenders, QueueMessages};
use ever_pinler_inbox_api::testing::conformance::{self, Bench};
use ever_pinler_inbox_api::{
    AddedMessage, ConversationState, Direction, ReadSpan, SenderId, SentMail, SentMessageId,
    Sorted, ThreadMessageId,
};
use ever_pinler_mail_api::MessageId;
use ever_pinler_mailbox_api::{Content, Head, IncomingMail, MailKey, MailText, SenderProof};
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_people_api::testing::{FakePeople, with_address};
use ever_pinler_people_api::{Contacts, ContactsAcross, EraseContact, MayErase};
use ever_pinler_subscribers_api::AudienceId;
use ever_pinler_test_utils::{FakeTransaction, TEST_NOW, Transactions, call_in, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use time::{Duration, OffsetDateTime};

use super::*;
use crate::InboxModule;
use crate::store::workspace;
use crate::tables::kinds::{AnswerClass, By, MailboxState, MailboxWay, SignedAddresses, SortedBy};
use crate::tables::tests::{a_vault, begin};
use crate::tables::{covered, mailbox, mailbox_project, message, not_known, text};

mod one_person;
mod who_wrote;

/// The module on a database, beside the fakes of the modules it asks.
pub(crate) struct ModuleBench {
    _database: TestDatabase,
    /// Fails the test when a statement leaves the workspace out.
    _statements: Option<NamedWorkspaces>,
    host: TestHost,
    db: Db,
    people: FakePeople,
    delivery: FakeDelivery,
}

impl ModuleBench {
    pub(crate) async fn new(role: Role) -> Self {
        let database = TestDatabase::migrated(InboxModule.migrations()).await;
        let (db, statements) = match role {
            Role::Owner => (database.app_as(role).await, None),
            Role::Runtime => {
                let (db, statements) = database.app_naming_workspaces().await;
                (db, Some(statements))
            }
        };
        let (people, delivery) = (FakePeople::default(), FakeDelivery::default());
        let host = TestHost::new(db.clone())
            .vault(a_vault())
            .offer::<dyn Contacts>(Arc::new(people.clone()))
            .offer::<dyn DeliverySend>(Arc::new(delivery.clone()))
            .offer::<dyn DeliverySenders>(Arc::new(delivery.clone()));
        // The mails of the suite came in before now, whatever minute they name.
        host.clock().advance(Duration::DAY);
        Self {
            _database: database,
            _statements: statements,
            host,
            db,
            people,
            delivery,
        }
    }

    /// Connects a mailbox and says for which project it is read.
    async fn connect(
        &self,
        txn: &TenantTxn,
        way: MailboxWay,
        projects: &[(ProjectId, OffsetDateTime)],
        read_until: Option<OffsetDateTime>,
    ) -> mailbox::Model {
        let is_a_service = way == MailboxWay::Service;
        let id = SystemIds.next();
        let row = mailbox::ActiveModel {
            workspace_id: Set(workspace(txn)),
            id: Set(id),
            way: Set(way),
            plugin: Set((!is_a_service).then(|| "ever.mailbox-fake".to_owned())),
            account_id: Set(SystemIds.next()),
            address: Set((!is_a_service).then(|| format!("{id}@example.com"))),
            state: Set(MailboxState::Works),
            reason: Set(None),
            state_since: Set(TEST_NOW),
            signed: Set(if is_a_service {
                SignedAddresses::NotKnown
            } else {
                SignedAddresses::Arrive
            }),
            read_until: Set(read_until),
            connected_by: Set(By(Actor::LocalOwner)),
            connected_at: Set(TEST_NOW),
            turn: Set(1),
        };
        let mailbox = row.insert(txn.conn()).await.expect("a mailbox");
        for (project, since) in projects {
            let row = mailbox_project::ActiveModel {
                workspace_id: Set(workspace(txn)),
                mailbox_id: Set(mailbox.id),
                project_id: Set(project.uuid()),
                since: Set(*since),
                until: Set(None),
            };
            let insert = mailbox_project::Entity::insert(row);
            let kept = insert.exec_without_returning(txn.conn()).await;
            kept.expect("a project of the mailbox");
        }
        mailbox
    }

    /// How many messages, texts and mails to ask about again this workspace has.
    async fn counts(&self, of: WorkspaceId) -> (u64, u64, u64) {
        let txn = begin(&self.db, of).await;
        let own = of.uuid();
        let messages = message::Entity::find().filter(message::Column::WorkspaceId.eq(own));
        let texts = text::Entity::find().filter(text::Column::WorkspaceId.eq(own));
        let again = not_known::Entity::find().filter(not_known::Column::WorkspaceId.eq(own));
        let counts = (
            messages.count(txn.conn()).await.expect("a number"),
            texts.count(txn.conn()).await.expect("a number"),
            again.count(txn.conn()).await.expect("a number"),
        );
        txn.commit().await.expect("read");
        counts
    }

    async fn set_state(&self, of: &Workspace, account: AccountId, state: MailboxState) {
        use mailbox::Column as C;
        let txn = begin(&self.db, of.id).await;
        let done = mailbox::Entity::update_many()
            .col_expr(C::State, Expr::value(state))
            .filter(C::WorkspaceId.eq(of.id.uuid()))
            .filter(C::AccountId.eq(account.0))
            .exec(txn.conn())
            .await;
        assert_eq!(done.expect("an answer").rows_affected, 1);
        txn.commit().await.expect("kept");
    }

    /// Takes a person out of `people`. Nobody told the inbox to erase anything yet.
    async fn erase(&self, of: &Workspace, contact: ContactId, project: Option<ProjectId>) {
        let owner = Principal {
            workspace: of.clone(),
            caller: Caller::LocalOwner,
        };
        let wanted = EraseContact {
            contact,
            project,
            by: MayErase::of(&owner).expect("an owner"),
            asked_by: "Tom, by mail".to_owned(),
            asked_at: TEST_NOW,
        };
        let transaction = FakeTransaction::begin();
        let call = call_in(of);
        let erased = ContactsAcross::erase(&self.people, &call, &transaction, wanted);
        let erased = erased.await.expect("an answer").expect("an erase");
        transaction.keep();
        assert!(erased.was_there);
    }

    /// The types of the events so far.
    fn events(&self) -> Vec<String> {
        let events = self.host.events().into_iter();
        events.map(|event| event.event_type.to_string()).collect()
    }
}

#[async_trait]
impl Transactions for ModuleBench {
    type Transaction = TenantTxn;

    async fn begin(&self, workspace: WorkspaceId) -> TenantTxn {
        self.db.begin(workspace).await
    }

    async fn keep(&self, transaction: TenantTxn) {
        self.db.keep(transaction).await;
    }

    async fn undo(&self, transaction: TenantTxn) {
        self.db.undo(transaction).await;
    }
}

#[async_trait]
impl Bench for ModuleBench {
    fn inbox(&self) -> Arc<dyn InboxThreads> {
        self.host.service::<dyn InboxThreads>(&InboxModule)
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        ProjectId(SystemIds.next())
    }

    async fn add_person(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        address: &str,
    ) -> ContactId {
        let transaction = FakeTransaction::begin();
        let wanted = with_address(project, address);
        let call = call_in(workspace);
        let found = self.people.find_or_create(&call, &transaction, wanted);
        let found = found.await.expect("an answer").expect("a person");
        transaction.keep();
        found.contact.id
    }

    async fn add_sender(
        &self,
        of: &Workspace,
        project: ProjectId,
        read: Option<ReadSpan>,
    ) -> SenderId {
        let sender = self.delivery.add_sender(of.id, project, "Ada at Acme").id;
        if let Some(span) = read {
            let txn = begin(&self.db, of.id).await;
            let projects = [(project, span.since)];
            let until = Some(span.until);
            let mailbox = self.connect(&txn, MailboxWay::Mailbox, &projects, until);
            let row = covered::ActiveModel {
                workspace_id: Set(workspace(&txn)),
                project_id: Set(project.uuid()),
                sender_id: Set(sender.uuid()),
                mailbox_id: Set(mailbox.await.id),
                since: Set(span.since),
                until: Set(None),
            };
            let insert = covered::Entity::insert(row);
            let kept = insert.exec_without_returning(txn.conn()).await;
            kept.expect("a sender whose answers are read");
            txn.commit().await.expect("kept");
        }
        sender
    }

    /// It is read for the projects whose answers somebody reads.
    async fn account(&self, of: &Workspace) -> AccountId {
        let txn = begin(&self.db, of.id).await;
        let covered = covered::Entity::find()
            .filter(covered::Column::WorkspaceId.eq(of.id.uuid()))
            .all(txn.conn())
            .await;
        let covered = covered.expect("an answer").into_iter();
        let projects: Vec<_> = covered
            .map(|row| (ProjectId(row.project_id), row.since))
            .collect();
        let service = self.connect(&txn, MailboxWay::Service, &projects, None);
        let account = AccountId(service.await.account_id);
        txn.commit().await.expect("kept");
        account
    }

    async fn stop_reading(&self, of: &Workspace, account: AccountId) {
        self.set_state(of, account, MailboxState::Paused).await;
    }

    async fn erase_person(&self, of: &Workspace, contact: ContactId) {
        self.erase(of, contact, None).await;
    }

    /// Writes the columns that say so. The rules and a person get a way of their own with the task that sorts.
    async fn sort(&self, of: &Workspace, id: ThreadMessageId, sorted: Sorted) {
        use message::Column as C;
        let txn = begin(&self.db, of.id).await;
        let by = if sorted.sure {
            SortedBy::Person
        } else {
            SortedBy::Rule
        };
        let done = message::Entity::update_many()
            .col_expr(C::Class, Expr::value(AnswerClass::from(sorted.class)))
            .col_expr(C::Sure, Expr::value(sorted.sure))
            .col_expr(C::SortedBy, Expr::value(by))
            .filter(C::WorkspaceId.eq(of.id.uuid()))
            .filter(C::Id.eq(id.uuid()))
            .exec(txn.conn())
            .await;
        assert_eq!(done.expect("an answer").rows_affected, 1);
        txn.commit().await.expect("kept");
    }
}

macro_rules! suite {
    ($($name:ident => $part:ident;)+) => {
        $(#[tokio::test]
        async fn $name() {
            for role in ROLES {
                conformance::$part(&ModuleBench::new(role).await).await;
            }
        })+
    };
}

suite! {
    a_record_and_a_person_have_one_conversation => one_conversation;
    a_message_is_added_once => adding;
    a_conversation_is_read_page_by_page => reading;
    whoever_wrote_may_get_an_answer => the_right_to_answer;
    their_own_mail_takes_a_never_again_back => taking_it_back;
    a_form_begins_a_conversation => starting_from_a_form;
    an_answer_finds_its_conversation => taking_in;
    a_mail_counts_where_it_is_read => serving;
    nobody_writes_with_somebody_who_was_erased => after_an_erase;
    an_automatic_answer_changes_no_turn => automatic_answers;
    a_person_counts_once => counting;
    a_sender_says_when_it_was_read => coverage;
    what_is_undone_did_not_happen => undoing;
}

/// A project of Acme with a person, a sender whose answers are read, and a service that hands over mails.
struct Desk {
    bench: Arc<ModuleBench>,
    acme: Workspace,
    project: ProjectId,
    ada: ContactId,
    sender: SenderId,
    account: AccountId,
}

impl Desk {
    async fn new() -> Self {
        let bench = Arc::new(ModuleBench::new(Role::Runtime).await);
        let [acme, _] = two_workspaces();
        let project = bench.add_project(&acme).await;
        let span = ReadSpan {
            since: TEST_NOW - Duration::DAY,
            until: TEST_NOW,
        };
        Self {
            ada: bench.add_person(&acme, project, "ada@example.com").await,
            sender: bench.add_sender(&acme, project, Some(span)).await,
            account: bench.account(&acme).await,
            project,
            acme,
            bench,
        }
    }

    fn letter(&self, mail: u128) -> OpenConversation {
        let (module, kind) = (
            ModuleId::from_static("emails"),
            RecordKind::from_static("email"),
        );
        OpenConversation {
            project: self.project,
            contact: self.ada,
            record: RecordRef::new(module, kind, Uuid::from_u128(7)),
            title: "Spring".to_owned(),
            sent: SentMail {
                id: SentMessageId(Uuid::from_u128(mail)),
                number: MessageId::new(&format!("letter-{mail}"), "example.com").ok(),
                sender: self.sender,
                group: None,
                version: None,
                at: TEST_NOW,
            },
            text: None,
        }
    }

    async fn open(&self, asked: OpenConversation) -> Conversation {
        let txn = self.bench.begin(self.acme.id).await;
        let service = self.bench.inbox();
        let opened = service.open(&call_in(&self.acme), &txn, asked).await;
        self.bench.keep(txn).await;
        opened.expect("an answer").expect("a conversation")
    }

    async fn take_in(&self, key: &str, mail: IncomingMail) -> Answer<TakenIn> {
        let asked = TakeIn {
            key: key.to_owned(),
            account: self.account,
            mail,
        };
        let service = self.bench.inbox();
        service.take_in(&call_in(&self.acme), asked).await
    }

    async fn about(&self, record: RecordRef) -> Vec<Conversation> {
        let asked = ReadConversations {
            project: self.project,
            which: WhichConversations::About(record),
        };
        let found = self.bench.inbox().read(&call_in(&self.acme), asked).await;
        found.expect("an answer")
    }

    async fn messages(&self, conversation: ConversationId) -> Vec<ThreadMessage> {
        let asked = AskMessages {
            project: self.project,
            conversation,
            after: None,
            limit: 100,
        };
        let service = self.bench.inbox();
        let page = service.messages(&call_in(&self.acme), asked).await;
        page.expect("an answer").expect("a page").messages
    }

    /// Sends a mail to Ada through `delivery`, which tells nobody here about it, and answers its number.
    async fn sends(&self, does: ServiceDoes) -> MessageId {
        let delivery = &self.bench.delivery;
        delivery.add_known(self.acme.id, self.project, self.ada, "ada@example.com");
        let own = ListSenders {
            project: self.project,
        };
        let senders = delivery.list(&call_in(&self.acme), own).await;
        let letters = Letters {
            project: self.project,
            sender: self.sender,
            sender_mark: senders.expect("an answer").remove(0).mark,
            audience: AudienceId(SystemIds.next()),
            contact: self.ada,
        };
        delivery.service_does(does);
        let message = letters.message(PurposeKind::Service, "Your trial ends tomorrow.");
        delivery.stand_by(&message.purpose);
        let messages = vec![message];
        let transaction = FakeTransaction::begin();
        let call = call_in(&self.acme);
        let queued = delivery.queue(&call, &transaction, QueueMessages { messages });
        queued.await.expect("an answer").expect("a queued mail");
        transaction.keep();
        delivery.work(TEST_NOW);
        delivery.taken().pop().expect("a mail that left").number
    }
}

/// A mail that says something and answers this one.
fn answer(number: Option<MessageId>) -> IncomingMail {
    let from = ever_pinler_mail_api::Address::parse("zoe@example.com");
    let text = MailText {
        subject: "Re: A word from Acme".to_owned(),
        text: Some("Tell me more.".to_owned()),
        ..MailText::default()
    };
    IncomingMail {
        head: Head {
            key: MailKey::new("a-mail").expect("a key"),
            number: MessageId::new("answer-1", "example.com").ok(),
            answers: number.into_iter().collect(),
            from: from.ok(),
            recipients: Vec::new(),
            at: TEST_NOW,
            automatic: None,
            sender_proof: SenderProof::NotSaid,
        },
        content: Content::Text(text),
    }
}

#[tokio::test]
async fn ten_at_once_open_one_conversation() {
    let desk = Arc::new(Desk::new().await);
    let calls = (1..=10).map(|mail| {
        let desk = Arc::clone(&desk);
        tokio::spawn(async move { desk.open(desk.letter(mail)).await.id })
    });
    let mut ids = Vec::new();
    for call in calls.collect::<Vec<_>>() {
        ids.push(call.await.expect("it ended"));
    }
    assert!(ids.iter().all(|id| *id == ids[0]), "{ids:?}");
    let messages = desk.messages(ids[0]).await;
    assert_eq!(messages.len(), 10, "each mail once");
}

#[tokio::test]
async fn ten_who_bring_one_answer_leave_one_message() {
    let desk = Arc::new(Desk::new().await);
    let id = desk.open(desk.letter(1)).await.id;
    let number = MessageId::new("letter-1", "example.com").expect("a number");
    let calls = (0..10).map(|call| {
        let desk = Arc::clone(&desk);
        let mail = answer(Some(number.clone()));
        // Half of them bring it under another name, as two ways to one mailbox do.
        let key = format!("mail-{}", call % 2);
        tokio::spawn(async move { desk.take_in(&key, mail).await })
    });
    for call in calls.collect::<Vec<_>>() {
        assert_eq!(call.await.expect("it ended"), Ok(TakenIn::Taken));
    }
    assert_eq!(desk.messages(id).await.len(), 2);
    assert_eq!(desk.bench.events(), ["inbox.message.received.v1"]);
}

#[tokio::test]
async fn an_answer_to_a_mail_only_delivery_knows_begins_the_conversation() {
    let desk = Desk::new().await;
    let number = desk.sends(ServiceDoes::Takes).await;
    assert_eq!(desk.about(test_record(1)).await, []);
    let taken = desk.take_in("mail-1", answer(Some(number))).await;
    assert_eq!(taken, Ok(TakenIn::Taken));

    let found = desk.about(test_record(1)).await;
    assert_eq!(found.len(), 1);
    let begun = &found[0];
    assert_eq!(begun.title, "A word from Acme", "the subject of our mail");
    assert_eq!(begun.state, ConversationState::Yours);
    let messages = desk.messages(begun.id).await;
    let told: Vec<_> = messages.iter().map(|one| one.direction).collect();
    assert_eq!(told, [Direction::Ours, Direction::Theirs]);
    assert_eq!(messages[1].sent, messages[0].sent, "it answers that one");
}

/// While one of our mails has no number yet, any mail could be the answer to it.
#[tokio::test]
async fn a_mail_nobody_knows_yet_is_brought_again_for_half_an_hour() {
    let desk = Desk::new().await;
    let number = desk.sends(ServiceDoes::AnswersLater).await;
    let theirs = || answer(Some(number.clone()));
    let stranger = || answer(MessageId::new("strange", "example.org").ok());

    let clock = desk.bench.host.clock();
    for minutes in [0, 10, 19] {
        clock.advance(Duration::minutes(minutes));
        for (key, mail) in [("mail-1", theirs()), ("mail-2", stranger())] {
            let error = desk.take_in(key, mail).await.expect_err("not yet");
            assert_eq!(
                (error.kind, &*error.code),
                (Failure::Retry, "not_known_yet")
            );
        }
        let kept = desk.bench.counts(desk.acme.id).await;
        assert_eq!(
            kept,
            (0, 0, 2),
            "no word of a mail, {minutes} minutes later"
        );
    }
    // The service says the number now, and the answer is still being brought.
    desk.bench.delivery.work(TEST_NOW + Duration::HOUR);
    assert_eq!(desk.take_in("mail-1", theirs()).await, Ok(TakenIn::Taken));
    assert_eq!(desk.about(test_record(1)).await.len(), 1);
    assert_eq!(desk.take_in("mail-1", theirs()).await, Ok(TakenIn::Taken));
    let (messages, _, again) = desk.bench.counts(desk.acme.id).await;
    assert_eq!(
        (messages, again),
        (2, 1),
        "the answer once, and the stranger"
    );
}

#[tokio::test]
async fn after_half_an_hour_a_mail_nobody_knows_is_not_ours() {
    let desk = Desk::new().await;
    desk.sends(ServiceDoes::AnswersLater).await;
    let stranger = || answer(MessageId::new("strange", "example.org").ok());
    let error = desk.take_in("mail-1", stranger()).await;
    assert_eq!(error.expect_err("not yet").code, "not_known_yet");
    desk.bench.host.clock().advance(Duration::minutes(30));
    let taken = desk.take_in("mail-1", stranger()).await;
    assert_eq!(taken, Ok(TakenIn::NotOurs));
    let kept = desk.bench.counts(desk.acme.id).await;
    assert_eq!(kept, (0, 0, 0), "nothing of it stays");
}

#[tokio::test]
async fn nothing_stays_of_a_mail_that_is_not_ours() {
    let desk = Desk::new().await;
    desk.open(desk.letter(1)).await;
    let before = desk.bench.counts(desk.acme.id).await;
    for (key, mail) in [
        ("mail-1", answer(None)),
        (
            "mail-2",
            answer(MessageId::new("strange", "example.org").ok()),
        ),
    ] {
        assert_eq!(desk.take_in(key, mail).await, Ok(TakenIn::NotOurs));
    }
    assert_eq!(desk.bench.counts(desk.acme.id).await, before);
    assert_eq!(desk.bench.events(), Vec::<String>::new());
}

/// A letter that comes back as a web page only is kept as text.
#[tokio::test]
async fn a_mail_without_a_plain_text_is_read_from_its_page() {
    let desk = Desk::new().await;
    let id = desk.open(desk.letter(1)).await.id;
    let mut mail = answer(MessageId::new("letter-1", "example.com").ok());
    mail.content = Content::Text(MailText {
        subject: "Re: Spring".to_owned(),
        html: Some("<p>Tell me <b>more</b>.</p>".to_owned()),
        ..MailText::default()
    });
    assert_eq!(desk.take_in("mail-1", mail).await, Ok(TakenIn::Taken));
    let messages = desk.messages(id).await;
    let kept = messages[1].text.as_deref().expect("a text");
    assert_eq!(kept.trim(), "Tell me more.");
}

#[tokio::test]
async fn without_delivery_an_answer_still_finds_its_conversation() {
    let desk = Desk::new().await;
    let id = desk.open(desk.letter(1)).await.id;
    let alone = TestHost::new(desk.bench.db.clone())
        .vault(a_vault())
        .offer::<dyn Contacts>(Arc::new(desk.bench.people.clone()));
    let service = alone.service::<dyn InboxThreads>(&InboxModule);
    let asked = TakeIn {
        key: "mail-1".to_owned(),
        account: desk.account,
        mail: answer(MessageId::new("letter-1", "example.com").ok()),
    };
    let call = call_in(&desk.acme);
    assert_eq!(service.take_in(&call, asked).await, Ok(TakenIn::Taken));
    assert_eq!(desk.messages(id).await.len(), 2);
    let asked = AskReplyAddresses {
        project: desk.project,
        sender: desk.sender,
        messages: vec![SentMessageId(Uuid::from_u128(1))],
    };
    let plain = service.reply_addresses(&call, asked).await;
    assert_eq!(
        plain,
        Ok(vec![None]),
        "nobody says the address of the sender"
    );
}

#[tokio::test]
async fn a_transaction_of_another_workspace_is_refused() {
    let desk = Desk::new().await;
    let [_, birch] = two_workspaces();
    let txn = desk.bench.begin(birch.id).await;
    let asked = AddMessage {
        key: "call-1".to_owned(),
        project: desk.project,
        conversation: desk.open(desk.letter(1)).await.id,
        message: AddedMessage::Theirs {
            text: "She called.".to_owned(),
            at: TEST_NOW,
            noted_by: Actor::LocalOwner,
        },
    };
    let service = desk.bench.inbox();
    let error = service.add(&call_in(&desk.acme), &txn, asked).await;
    assert_eq!(error.expect_err("a mistake").code, "other_workspace");
    desk.bench.undo(txn).await;
}
