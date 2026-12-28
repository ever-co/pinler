// SPDX-License-Identifier: Apache-2.0
//! What the tables hold and refuse, and that no workspace sees or takes along the rows of another.

use std::sync::Arc;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::async_trait;
use ever_pinler_core::env::Env;
use ever_pinler_core::id::{IdGenerator as _, SystemIds, WorkspaceId};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Probe, Role, TestDatabase, broken_rule};
use ever_pinler_db::{Db, DbErr, TenantTxn};
use ever_pinler_mailbox_api::Attachment;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{DataPlan as _, ExportSink, Module as _, ModuleContext, PlanError};
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use ever_pinler_vault::MasterKeyVault;
use sea_orm::ActiveValue::Set;
use sea_orm::prelude::Uuid;
use sea_orm::{EntityTrait as _, PaginatorTrait as _};
use serde_json::{Value, json};

use super::kinds::{
    AnswerClass, AutomaticKind, By, ConversationKind, ConversationState, Direction, MailboxState,
    MailboxWay, SenderProof, SignedAddresses, SortedBy, Way,
};
use super::words::{Attached, Words};
use super::*;
use crate::InboxModule;
use crate::data::InboxPlan;

/// A vault that seals.
pub(crate) fn a_vault() -> Arc<MasterKeyVault> {
    let variables = [("PINLER_CREDENTIALS_SECRET", "7a".repeat(32))];
    let variables = variables.map(|(name, value)| (name.to_owned(), value));
    let env: Env<std::collections::HashMap<String, String>> = Env::from_source(variables.into());
    let sealing = env.declared(&MasterKeyVault::variables());
    let vault = MasterKeyVault::read(&sealing.expect("its variables"));
    Arc::new(vault.expect("a key"))
}

/// The module over a database with its tables, with a vault that seals.
pub(crate) async fn running() -> (TestDatabase, ModuleContext) {
    let database = TestDatabase::migrated(InboxModule.migrations()).await;
    let host = TestHost::new(database.app_as(Role::Runtime).await).vault(a_vault());
    let cx = host.context(&InboxModule);
    (database, cx)
}

pub(crate) async fn begin(db: &Db, workspace: WorkspaceId) -> TenantTxn {
    let scope = TenantScope::for_workspace(workspace);
    db.tenant_txn(&scope).await.expect("a transaction")
}

fn a_conversation(txn: &TenantTxn) -> conversation::ActiveModel {
    conversation::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        project_id: Set(SystemIds.next()),
        contact_id: Set(SystemIds.next()),
        record_module: Set("emails".to_owned()),
        record_kind: Set("email".to_owned()),
        record_id: Set(SystemIds.next()),
        kind: Set(ConversationKind::Mail),
        title: Set(Words("Spring".to_owned())),
        state: Set(ConversationState::Theirs),
        later_until: Set(None),
        given_to: Set(None),
        waits_since: Set(None),
        away_until: Set(None),
        last_at: Set(TEST_NOW),
        last_word_id: Set(None),
        turn: Set(1),
        created_at: Set(TEST_NOW),
        flooded_at: Set(None),
    }
}

/// An answer that came through a mailbox.
fn an_answer(txn: &TenantTxn, conversation: Uuid) -> message::ActiveModel {
    message::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        conversation_id: Set(conversation),
        project_id: Set(SystemIds.next()),
        contact_id: Set(SystemIds.next()),
        direction: Set(Direction::Theirs),
        way: Set(Way::Mailbox),
        mailbox_id: Set(Some(SystemIds.next())),
        was_spam: Set(true),
        writer_id: Set(Some(SystemIds.next())),
        written_from: Set(Some(Words("zoe@example.com".to_owned()))),
        sender_proof: Set(Some(SenderProof::NotSaid)),
        left_out: Set(false),
        happened_at: Set(TEST_NOW),
        taken_at: Set(TEST_NOW),
        mail_number: Set(Some("<answer@example.com>".to_owned())),
        number_hash: Set(Some(vec![1; 32])),
        sent_id: Set(None),
        answers_id: Set(Some(SystemIds.next())),
        sender_id: Set(Some(SystemIds.next())),
        group_id: Set(None),
        version_module: Set(None),
        version_kind: Set(None),
        version_id: Set(None),
        automatic: Set(None),
        class: Set(None),
        sure: Set(None),
        sorted_by: Set(None),
        noted_by: Set(None),
        key: Set(None),
        key_content: Set(None),
    }
}

/// One row in every table: a conversation with an answer that was sorted, the key of the workspace, a mailbox that is read
/// for one sender, a mail to ask about again, and a record of another part.
pub(crate) async fn fill(txn: &TenantTxn) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let conversation = a_conversation(txn);
    let answer = an_answer(txn, *conversation.id.as_ref());
    let message = *answer.id.as_ref();
    let insert = conversation::Entity::insert(conversation);
    insert.exec_without_returning(txn.conn()).await?;
    let insert = message::Entity::insert(answer);
    insert.exec_without_returning(txn.conn()).await?;
    let text = text::ActiveModel {
        workspace_id: Set(workspace),
        message_id: Set(message),
        subject: Set(Some(Words("Re: Spring".to_owned()))),
        text: Set(Words("Tell me more.".to_owned())),
        shortened: Set(false),
        attachments: Set(Some(Attached(vec![Attachment {
            name: "plan.pdf".to_owned(),
            bytes: 2_000,
            kind: Some("application/pdf".to_owned()),
        }]))),
    };
    let insert = text::Entity::insert(text);
    insert.exec_without_returning(txn.conn()).await?;
    let sorting = sorting::ActiveModel {
        workspace_id: Set(workspace),
        id: Set(SystemIds.next()),
        message_id: Set(message),
        sorted_by: Set(SortedBy::Person),
        class: Set(AnswerClass::Interested),
        sure: Set(true),
        by_person: Set(Some(By(Actor::LocalOwner))),
        sorted_at: Set(TEST_NOW),
    };
    let insert = sorting::Entity::insert(sorting);
    insert.exec_without_returning(txn.conn()).await?;
    fill_mailbox(txn).await?;
    let elsewhere = elsewhere::ActiveModel {
        workspace_id: Set(workspace),
        project_id: Set(SystemIds.next()),
        module: Set("mentions".to_owned()),
        kind: Set("letter".to_owned()),
        record_id: Set(SystemIds.next()),
        contact_id: Set(None),
        waits: Set(true),
        changed_at: Set(TEST_NOW),
    };
    let insert = elsewhere::Entity::insert(elsewhere);
    insert.exec_without_returning(txn.conn()).await?;
    let key = key::ActiveModel {
        workspace_id: Set(workspace),
        // Two workspaces never have the same bytes here, so the number tells them apart in the test of a move.
        number: Set(i32::from(txn.scope().workspace().uuid().as_bytes()[15])),
        sealed: Set(seal(txn.scope().workspace())),
        used_for_new: Set(true),
        made_at: Set(TEST_NOW),
    };
    let insert = key::Entity::insert(key);
    insert.exec_without_returning(txn.conn()).await.map(drop)
}

/// A mailbox somebody connected and that works.
fn a_mailbox(txn: &TenantTxn) -> mailbox::ActiveModel {
    mailbox::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        way: Set(MailboxWay::Mailbox),
        plugin: Set(Some("ever.mailbox-fake".to_owned())),
        account_id: Set(SystemIds.next()),
        address: Set(Some("hello@example.com".to_owned())),
        state: Set(MailboxState::Works),
        reason: Set(None),
        state_since: Set(TEST_NOW),
        signed: Set(SignedAddresses::Arrive),
        read_until: Set(None),
        connected_by: Set(By(Actor::LocalOwner)),
        connected_at: Set(TEST_NOW),
        turn: Set(1),
    }
}

async fn fill_mailbox(txn: &TenantTxn) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let row = a_mailbox(txn);
    let (mailbox, project) = (*row.id.as_ref(), SystemIds.next());
    let insert = mailbox::Entity::insert(row);
    insert.exec_without_returning(txn.conn()).await?;
    let row = mailbox_project::ActiveModel {
        workspace_id: Set(workspace),
        mailbox_id: Set(mailbox),
        project_id: Set(project),
        since: Set(TEST_NOW),
        until: Set(None),
    };
    let insert = mailbox_project::Entity::insert(row);
    insert.exec_without_returning(txn.conn()).await?;
    let row = covered::ActiveModel {
        workspace_id: Set(workspace),
        project_id: Set(project),
        sender_id: Set(SystemIds.next()),
        mailbox_id: Set(mailbox),
        since: Set(TEST_NOW),
        until: Set(None),
    };
    let insert = covered::Entity::insert(row);
    insert.exec_without_returning(txn.conn()).await?;
    let row = not_known::ActiveModel {
        workspace_id: Set(workspace),
        // The hash of the name of a mail is another one in each workspace here, as it is for two services.
        key_hash: Set(workspace.as_bytes().repeat(2)),
        first_at: Set(TEST_NOW),
    };
    let insert = not_known::Entity::insert(row);
    insert.exec_without_returning(txn.conn()).await.map(drop)
}

/// A made-up key, sealed as the module seals its own.
fn seal(workspace: WorkspaceId) -> Vec<u8> {
    use ever_pinler_core::secret::Secret;
    use ever_pinler_vault::{SealedFor, Vault as _};
    let sealed_for = SealedFor::workspace(workspace, "inbox.reply-address");
    let sealed = a_vault().seal(&sealed_for, &Secret::new("made-up".to_owned()));
    sealed.expect("a sealed key").0
}

#[tokio::test]
async fn no_workspace_sees_the_rows_of_another() {
    let database = TestDatabase::migrated(InboxModule.migrations()).await;
    let probe = Probe::start(&database, fill).await;
    probe.expect("no leak");
}

/// Takes out what only a mail of theirs has.
fn came_from_nowhere(row: &mut message::ActiveModel) {
    row.mailbox_id = Set(None);
    row.was_spam = Set(false);
    row.writer_id = Set(None);
    row.written_from = Set(None);
    row.sender_proof = Set(None);
}

/// What makes a good row a broken one.
type Change<T> = fn(&mut T);

#[tokio::test]
async fn the_database_refuses_a_conversation_that_is_none() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let conversation = |change: Change<conversation::ActiveModel>| {
        let mut row = a_conversation(&txn);
        change(&mut row);
        row
    };
    assert_eq!(broken_rule(&txn, conversation(|_| {})).await, None);
    let broken: [(Change<conversation::ActiveModel>, &str); 5] = [
        (
            |row| row.title = Set(Words(String::new())),
            "inbox_conversations_title",
        ),
        (
            |row| row.title = Set(Words("x".repeat(301))),
            "inbox_conversations_title",
        ),
        (
            |row| row.state = Set(ConversationState::Later),
            "inbox_conversations_later",
        ),
        (
            |row| row.later_until = Set(Some(TEST_NOW)),
            "inbox_conversations_later",
        ),
        (
            |row| row.state = Set(ConversationState::Yours),
            "inbox_conversations_waits",
        ),
    ];
    for (change, rule) in broken {
        let found = broken_rule(&txn, conversation(change)).await;
        assert_eq!(found.as_deref(), Some(rule));
    }

    let first = a_conversation(&txn);
    let mut second = first.clone();
    second.id = Set(SystemIds.next());
    let insert = conversation::Entity::insert(first);
    let kept = insert.exec_without_returning(txn.conn()).await;
    kept.expect("a conversation");
    let found = broken_rule(&txn, second.clone()).await;
    let one = "inbox_conversations_one_a_record";
    assert_eq!(found.as_deref(), Some(one), "one record and one person");
    second.contact_id = Set(SystemIds.next());
    assert_eq!(broken_rule(&txn, second).await, None, "another person");
}

#[tokio::test]
async fn the_database_refuses_a_message_that_is_none() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let conversation = a_conversation(&txn);
    let id = *conversation.id.as_ref();
    let insert = conversation::Entity::insert(conversation);
    let kept = insert.exec_without_returning(txn.conn()).await;
    kept.expect("a conversation");
    let answer = |change: Change<message::ActiveModel>| {
        let mut row = an_answer(&txn, id);
        change(&mut row);
        row
    };
    assert_eq!(broken_rule(&txn, answer(|_| {})).await, None);
    let ours = answer(|row| {
        came_from_nowhere(row);
        row.direction = Set(Direction::Ours);
        row.sent_id = row.answers_id.clone();
        row.answers_id = Set(None);
    });
    assert_eq!(broken_rule(&txn, ours).await, None);

    let broken: [(Change<message::ActiveModel>, &str); 11] = [
        (
            |row| row.sent_id = Set(Some(SystemIds.next())),
            "inbox_messages_direction",
        ),
        (
            |row| {
                row.direction = Set(Direction::Ours);
                row.answers_id = Set(None);
            },
            "inbox_messages_came",
        ),
        (
            |row| row.written_from = Set(Some(Words("x".repeat(321)))),
            "inbox_messages_written_from",
        ),
        (
            |row| {
                came_from_nowhere(row);
                row.direction = Set(Direction::Ours);
            },
            "inbox_messages_direction",
        ),
        (
            |row| {
                came_from_nowhere(row);
                row.direction = Set(Direction::Ours);
                row.answers_id = Set(None);
                row.automatic = Set(Some(AutomaticKind::Away));
            },
            "inbox_messages_direction",
        ),
        (|row| row.number_hash = Set(None), "inbox_messages_number"),
        (
            |row| row.number_hash = Set(Some(vec![1; 31])),
            "inbox_messages_number",
        ),
        (
            |row| row.version_id = Set(Some(SystemIds.next())),
            "inbox_messages_version",
        ),
        (
            |row| row.class = Set(Some(AnswerClass::Question)),
            "inbox_messages_sorted",
        ),
        (
            |row| row.key = Set(Some("call-1".to_owned())),
            "inbox_messages_key",
        ),
        (
            |row| row.conversation_id = Set(SystemIds.next()),
            "inbox_messages_conversation",
        ),
    ];
    for (change, rule) in broken {
        let found = broken_rule(&txn, answer(change)).await;
        assert_eq!(found.as_deref(), Some(rule));
    }

    let insert = message::Entity::insert(answer(|_| {}));
    let kept = insert.exec_without_returning(txn.conn()).await;
    kept.expect("a message");
    let found = broken_rule(&txn, answer(|_| {})).await;
    assert_eq!(found.as_deref(), Some("inbox_messages_one_a_number"));
}

#[tokio::test]
async fn the_database_refuses_a_mailbox_that_is_none() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let mailbox = |change: Change<mailbox::ActiveModel>| {
        let mut row = a_mailbox(&txn);
        change(&mut row);
        row
    };
    let removed = mailbox(|row| {
        row.address = Set(None);
        row.state = Set(MailboxState::Removed);
    });
    assert_eq!(broken_rule(&txn, removed).await, None);
    let service = mailbox(|row| {
        row.way = Set(MailboxWay::Service);
        row.plugin = Set(None);
        row.address = Set(None);
    });
    assert_eq!(broken_rule(&txn, service).await, None);

    let broken: [(Change<mailbox::ActiveModel>, &str); 4] = [
        (|row| row.plugin = Set(None), "inbox_mailboxes_way"),
        (|row| row.address = Set(None), "inbox_mailboxes_address"),
        (
            |row| row.state = Set(MailboxState::Removed),
            "inbox_mailboxes_address",
        ),
        (
            |row| {
                row.way = Set(MailboxWay::Service);
                row.plugin = Set(None);
            },
            "inbox_mailboxes_address",
        ),
    ];
    for (change, rule) in broken {
        let found = broken_rule(&txn, mailbox(change)).await;
        assert_eq!(found.as_deref(), Some(rule));
    }

    let first = mailbox(|_| {});
    let mut second = first.clone();
    second.id = Set(SystemIds.next());
    let insert = mailbox::Entity::insert(first);
    let kept = insert.exec_without_returning(txn.conn()).await;
    kept.expect("a mailbox");
    let found = broken_rule(&txn, second.clone()).await;
    let one = "inbox_mailboxes_one_an_account";
    assert_eq!(found.as_deref(), Some(one), "one account opens one mailbox");
    // Two workspaces that become one can both read the same mailbox. An answer is known by its number, so it stays once.
    second.account_id = Set(SystemIds.next());
    assert_eq!(broken_rule(&txn, second).await, None);
}

#[tokio::test]
async fn a_text_is_never_printed() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    fill(&txn).await.expect("a row in every table");
    let found = text::Entity::find().one(txn.conn()).await;
    let found = found.expect("an answer").expect("a text");
    let printed = format!("{found:?} {:?}", text::ActiveModel::from(found.clone()));
    assert!(printed.contains("13 bytes"), "{printed}");
    for word in ["Tell me more", "Spring", "plan.pdf"] {
        assert!(!printed.contains(word), "{printed}");
    }
    let found = message::Entity::find().one(txn.conn()).await;
    let printed = format!("{:?}", found.expect("an answer").expect("a message"));
    assert!(!printed.contains("zoe@"), "{printed}");
}

/// What an export gave out.
#[derive(Default)]
pub(crate) struct Rows(pub(crate) Vec<(TableName, Value)>);

#[async_trait]
impl ExportSink for Rows {
    async fn row(&mut self, table: &TableName, row: Value) -> Result<(), PlanError> {
        self.0.push((table.clone(), row));
        Ok(())
    }
}

#[tokio::test]
async fn the_data_goes_with_its_workspace_and_only_its_own() {
    let (database, cx) = running().await;
    let [acme, birch] = two_workspaces().map(|workspace| workspace.id);
    for workspace in [acme, birch] {
        let txn = begin(cx.db(), workspace).await;
        fill(&txn).await.expect("a row in every table");
        txn.commit().await.expect("kept");
    }
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let export = async |workspace| {
        let mut rows = Rows::default();
        let done = InboxPlan.export(&cx, &txn, workspace, &mut rows).await;
        done.expect("rows");
        rows.0
    };
    let of_table = |rows: &[(TableName, Value)], name: &TableName| {
        rows.iter().filter(|(table, _)| table == name).count()
    };
    let rows = export(acme).await;
    let every = InboxPlan.tables();
    assert_eq!(every.len(), 10);
    for table in &every {
        assert_eq!(of_table(&rows, table), 1, "{table}");
    }
    assert!(
        rows.iter()
            .all(|(_, row)| row["workspace_id"] == json!(acme.uuid()))
    );
    assert!(rows.iter().all(|(_, row)| row.get("sealed").is_none()));

    let moved = InboxPlan.relocate(&cx, &txn, acme, birch).await;
    moved.expect("moved");
    assert_eq!(export(acme).await.len(), 0);
    let rows = export(birch).await;
    for table in &every {
        assert_eq!(of_table(&rows, table), 2, "{table}");
    }
    let for_new = rows
        .iter()
        .filter(|(_, row)| row["used_for_new"] == json!(true));
    assert_eq!(for_new.count(), 1, "it goes on with its own key");
    InboxPlan.erase(&cx, &txn, birch).await.expect("erased");
    assert_eq!(export(birch).await.len(), 0);
}

#[tokio::test]
async fn no_message_goes_before_what_it_says() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    fill(&txn).await.expect("a row in every table");
    let attempt = txn.nested().await.expect("a transaction");
    let gone = message::Entity::delete_many().exec(attempt.conn()).await;
    assert!(gone.is_err(), "its text names it");
    attempt.rollback().await.expect("undone");
    let count = message::Entity::find().count(txn.conn()).await;
    assert_eq!(count.expect("a number"), 1);
}
