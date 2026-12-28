// SPDX-License-Identifier: Apache-2.0
//! What the tables hold and refuse, and that no workspace sees or takes along the rows of another.

use std::collections::BTreeSet;

use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::async_trait;
use ever_pinler_core::id::{IdGenerator as _, SystemIds, WorkspaceId};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Probe, Role, TestDatabase, broken_rule};
use ever_pinler_db::{Db, DbErr, TenantTxn, page_of};
use ever_pinler_mail_sender_api::{DnsRecord, RecordFound, RecordKind};
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{DataPlan as _, ExportSink, Module as _, ModuleContext, PlanError};
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::prelude::Uuid;
use sea_orm::{ActiveModelTrait as _, ColumnTrait as _, EntityTrait as _, QueryFilter as _};
use serde_json::{Value, json};

use super::kinds::{
    BlockLevel, By, DomainState, EntryReason, Hours, LiftedAs, PauseReason, SenderSetup, Uses,
    Week, When,
};
use super::records::{Record, Records};
use super::*;
use crate::DeliveryModule;
use crate::blocks::tests::{ONE_KEY, vault};
use crate::data::DeliveryPlan;

async fn running() -> (TestDatabase, ModuleContext) {
    let database = TestDatabase::migrated(DeliveryModule.migrations()).await;
    let host = TestHost::new(database.app_as(Role::Runtime).await).vault(vault(&ONE_KEY));
    let cx = host.context(&DeliveryModule);
    (database, cx)
}

async fn begin(db: &Db, workspace: WorkspaceId) -> TenantTxn {
    let scope = TenantScope::for_workspace(workspace);
    db.tenant_txn(&scope).await.expect("a transaction")
}

/// Letters at any time and newsletters in the mornings, which is neither of the defaults.
fn some_hours() -> Hours {
    let mornings = Week {
        days: (1..=5).collect(),
        from: 6,
        to: 12,
    };
    let chosen = [
        (PurposeKind::Outreach, When::AnyTime),
        (PurposeKind::Marketing, When::Within(mornings)),
    ];
    Hours(chosen.into())
}

fn a_domain(txn: &TenantTxn, project: Uuid) -> domain::ActiveModel {
    let key = DnsRecord {
        kind: RecordKind::Txt,
        name: "s1._domainkey.example.com".to_owned(),
        value: "v=DKIM1; p=abc".to_owned(),
        found: RecordFound::Missing,
    };
    domain::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        project_id: Set(project),
        name: Set("example.com".to_owned()),
        plugin: Set("mail-sender-fake".to_owned()),
        account_id: Set(SystemIds.next()),
        state: Set(DomainState::Waiting),
        records: Set(Records(vec![Record::from(key)])),
        dkim_selector: Set(None),
        missed_since: Set(None),
        checked_at: Set(Some(TEST_NOW)),
        next_check_at: Set(None),
        proven_at: Set(None),
        reminded: Set(0),
        added_by: Set(By(Actor::LocalOwner)),
        created_at: Set(TEST_NOW),
        turn: Set(1),
    }
}

/// A sender that is not connected yet.
fn a_sender(txn: &TenantTxn, project: Uuid) -> sender::ActiveModel {
    let uses = BTreeSet::from([PurposeKind::Outreach, PurposeKind::Reply]);
    sender::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        project_id: Set(project),
        name: Set("Ada of Acme".to_owned()),
        address: Set("ada@example.com".to_owned()),
        reply_to: Set(None),
        company: Set(None),
        postal_address: Set(None),
        privacy_page: Set(None),
        plugin: Set(None),
        account_id: Set(None),
        domain_id: Set(None),
        uses: Set(Uses(uses)),
        hours: Set(some_hours()),
        time_zone: Set(None),
        most_a_day: Set(None),
        count_clicks: Set(false),
        state: Set(SenderSetup::Testing),
        mark: Set("0a".repeat(32)),
        is_default: Set(false),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
        deleted_at: Set(None),
        turn: Set(1),
    }
}

fn a_pause(txn: &TenantTxn, sender: Uuid, because: PauseReason) -> sender_pause::ActiveModel {
    sender_pause::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        sender_id: Set(sender),
        because: Set(because),
        note: Set(None),
        paused_by: Set(By(Actor::LocalOwner)),
        paused_at: Set(TEST_NOW),
    }
}

fn some_settings(txn: &TenantTxn, project: Uuid) -> settings::ActiveModel {
    settings::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(project),
        leave_out_shared: Set(true),
        hours: Set(some_hours()),
        changed_by: Set(By(Actor::LocalOwner)),
        changed_at: Set(TEST_NOW),
    }
}

/// Somebody who marked a mail as spam.
fn a_block(txn: &TenantTxn, project: Uuid) -> block::ActiveModel {
    block::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        project_id: Set(project),
        level: Set(BlockLevel::Workspace),
        audience_id: Set(None),
        reason: Set(EntryReason::Complaint),
        only_here: Set(false),
        company: Set(false),
        mark: Set(vec![7; 32]),
        shown: Set(Some("tom@example.com".to_owned())),
        others: Set(vec!["tom@example.org".to_owned()]),
        contact_id: Set(Some(SystemIds.next())),
        happened_at: Set(Some(TEST_NOW)),
        last_said_at: Set(TEST_NOW),
        because: Set(None),
        piece: Set(None),
        origin: Set(None),
        note: Set(None),
        noted_by: Set(By(Actor::LocalOwner)),
        noted_at: Set(TEST_NOW),
        lifted_at: Set(None),
        lifted_as: Set(None),
        lifted_by: Set(None),
        lifted_why: Set(None),
        consent_id: Set(None),
    }
}

fn a_piece(txn: &TenantTxn, project: Uuid) -> import_piece::ActiveModel {
    import_piece::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        id: Set(SystemIds.next()),
        project_id: Set(project),
        key: Set("list-1".to_owned()),
        lines: Set(vec![7; 32]),
        new: Set(12),
        stopped: Set(0),
        taken_at: Set(TEST_NOW),
    }
}

/// Somebody on the list with the key and the mark they are found by, and the piece of a list that was taken over.
async fn fill_the_list(cx: &ModuleContext, txn: &TenantTxn, project: Uuid) -> Result<(), DbErr> {
    marks::Marks::of(cx, txn).await.expect("a key");
    let workspace_id = Set(txn.scope().workspace().uuid());
    let separate = clients::ActiveModel {
        workspace_id: workspace_id.clone(),
        separate: Set(true),
        changed_by: Set(By(Actor::LocalOwner)),
        changed_at: Set(TEST_NOW),
    };
    clients::Entity::insert(separate)
        .exec_without_returning(txn.conn())
        .await?;
    let block = a_block(txn, project).insert(txn.conn()).await?;
    let mark = block_mark::ActiveModel {
        workspace_id,
        mark: Set(block.mark),
        block_id: Set(block.id),
    };
    block_mark::Entity::insert(mark)
        .exec_without_returning(txn.conn())
        .await?;
    a_piece(txn, project).insert(txn.conn()).await.map(drop)
}

/// A sender that writes from this domain.
fn from_domain(txn: &TenantTxn, domain: &domain::Model) -> sender::ActiveModel {
    let mut sender = a_sender(txn, domain.project_id);
    sender.plugin = Set(Some(domain.plugin.clone()));
    sender.account_id = Set(Some(domain.account_id));
    sender.domain_id = Set(Some(domain.id));
    sender
}

/// One row in every table: a paused sender that writes from its domain, in a project with settings and somebody on its list.
async fn fill(cx: &ModuleContext, txn: &TenantTxn) -> Result<(), DbErr> {
    let project = SystemIds.next();
    fill_the_list(cx, txn, project).await?;
    let domain = a_domain(txn, project).insert(txn.conn()).await?;
    let sender = from_domain(txn, &domain).insert(txn.conn()).await?;
    sender_pause::Entity::insert(a_pause(txn, sender.id, PauseReason::Complaints))
        .exec_without_returning(txn.conn())
        .await?;
    settings::Entity::insert(some_settings(txn, project))
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

#[tokio::test]
async fn no_workspace_sees_the_rows_of_another() {
    let (database, cx) = running().await;
    let probe = Probe::start(&database, async |txn: &TenantTxn| fill(&cx, txn).await).await;
    probe.expect("no leak");
}

#[tokio::test]
async fn a_row_reads_back_as_it_was_written() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let project = SystemIds.next();
    let mut sender = a_sender(&txn, project);
    sender.state = Set(SenderSetup::Open);
    let sender = sender.insert(txn.conn()).await.expect("a sender");
    let mut pause = a_pause(&txn, sender.id, PauseReason::ByHand);
    pause.note = Set(Some("We are moving.".to_owned()));
    let pause = pause.insert(txn.conn()).await.expect("a pause");
    let settings = some_settings(&txn, project).insert(txn.conn()).await;
    let settings = settings.expect("settings");
    let domain = a_domain(&txn, project).insert(txn.conn()).await;
    let domain = domain.expect("a domain");

    let found = sender::Entity::find().all(txn.conn()).await;
    assert_eq!(found.expect("the senders"), [sender]);
    let found = sender_pause::Entity::find().all(txn.conn()).await;
    assert_eq!(found.expect("the pauses"), [pause]);
    let found = settings::Entity::find().all(txn.conn()).await;
    assert_eq!(found.expect("the settings"), [settings]);
    let found = domain::Entity::find().all(txn.conn()).await;
    assert_eq!(found.expect("the domains"), [domain]);
}

/// What makes a good row a broken one.
type Change<T> = fn(&mut T);

#[tokio::test]
async fn the_database_refuses_a_sender_that_is_none() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let sender = |change: Change<sender::ActiveModel>| {
        let mut row = a_sender(&txn, SystemIds.next());
        change(&mut row);
        row
    };
    assert_eq!(broken_rule(&txn, sender(|_| {})).await, None);
    let broken: [(Change<sender::ActiveModel>, &str); 13] = [
        (|row| row.name = Set(String::new()), "delivery_senders_name"),
        (
            |row| row.name = Set("x".repeat(81)),
            "delivery_senders_name",
        ),
        (
            |row| row.address = Set("x".repeat(255)),
            "delivery_senders_address",
        ),
        (
            |row| row.reply_to = Set(Some("x".repeat(255))),
            "delivery_senders_address",
        ),
        (
            |row| row.address = Set("Ada@example.com".to_owned()),
            "delivery_senders_one_form",
        ),
        (
            |row| row.reply_to = Set(Some("Desk@example.com".to_owned())),
            "delivery_senders_one_form",
        ),
        (
            |row| row.account_id = Set(Some(SystemIds.next())),
            "delivery_senders_account",
        ),
        (
            |row| row.domain_id = Set(Some(SystemIds.next())),
            "delivery_senders_account",
        ),
        (
            |row| row.uses = Set(Uses(BTreeSet::new())),
            "delivery_senders_uses",
        ),
        (
            |row| row.most_a_day = Set(Some(0)),
            "delivery_senders_most_a_day",
        ),
        (
            |row| row.hours = Set(Hours([(PurposeKind::Service, When::AnyTime)].into())),
            "delivery_senders_hours",
        ),
        (
            |row| row.mark = Set("0A".repeat(32)),
            "delivery_senders_mark",
        ),
        (
            |row| {
                row.is_default = Set(true);
                row.deleted_at = Set(Some(TEST_NOW));
            },
            "delivery_senders_deleted",
        ),
    ];
    for (change, rule) in broken {
        let found = broken_rule(&txn, sender(change)).await;
        assert_eq!(found.as_deref(), Some(rule));
    }
}

#[tokio::test]
async fn a_project_has_one_sender_for_an_address_and_one_it_writes_from() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let project = SystemIds.next();
    let mut first = a_sender(&txn, project);
    first.is_default = Set(true);
    let first = first.insert(txn.conn()).await.expect("a sender");

    let same = a_sender(&txn, project);
    let found = broken_rule(&txn, same.clone()).await;
    assert_eq!(found.as_deref(), Some("delivery_senders_one_an_address"));
    let elsewhere = a_sender(&txn, SystemIds.next());
    assert_eq!(broken_rule(&txn, elsewhere).await, None);
    let mut second = a_sender(&txn, project);
    second.address = Set("bo@example.com".to_owned());
    second.is_default = Set(true);
    let found = broken_rule(&txn, second).await;
    assert_eq!(found.as_deref(), Some("delivery_senders_one_default"));

    let mut deleted: sender::ActiveModel = first.into();
    deleted.is_default = Set(false);
    deleted.deleted_at = Set(Some(TEST_NOW));
    deleted.update(txn.conn()).await.expect("deleted");
    assert_eq!(broken_rule(&txn, same).await, None, "its address is free");
}

#[tokio::test]
async fn the_database_refuses_a_domain_that_is_none() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let project = SystemIds.next();
    let kept = a_domain(&txn, project).insert(txn.conn()).await;
    let kept = kept.expect("a domain");
    let again = |change: Change<domain::ActiveModel>| {
        let mut row = a_domain(&txn, project);
        row.account_id = Set(kept.account_id);
        change(&mut row);
        row
    };
    let elsewhere = again(|row| row.account_id = Set(SystemIds.next()));
    assert_eq!(broken_rule(&txn, elsewhere).await, None);
    let proven = again(|row| {
        row.name = Set("news.example.com".to_owned());
        row.state = Set(DomainState::Proven);
        row.proven_at = Set(Some(TEST_NOW));
    });
    assert_eq!(broken_rule(&txn, proven).await, None);

    let broken: [(Change<domain::ActiveModel>, &str); 5] = [
        (|_| {}, "delivery_domains_one_an_account"),
        (
            |row| row.name = Set("x".repeat(254)),
            "delivery_domains_name",
        ),
        (
            |row| row.state = Set(DomainState::Broken),
            "delivery_domains_state",
        ),
        (
            |row| row.proven_at = Set(Some(TEST_NOW)),
            "delivery_domains_state",
        ),
        (|row| row.reminded = Set(-1), "delivery_domains_reminded"),
    ];
    for (change, rule) in broken {
        let found = broken_rule(&txn, again(change)).await;
        assert_eq!(found.as_deref(), Some(rule));
    }
}

#[tokio::test]
async fn the_database_refuses_an_entry_that_is_none() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let project = SystemIds.next();
    let entry = |change: Change<block::ActiveModel>| {
        let mut row = a_block(&txn, project);
        change(&mut row);
        row
    };
    let good: [Change<block::ActiveModel>; 5] = [
        |_| {},
        |row| {
            row.level = Set(BlockLevel::Audience);
            row.audience_id = Set(Some(SystemIds.next()));
            row.reason = Set(EntryReason::NotThisAudience);
        },
        |row| {
            row.reason = Set(EntryReason::Erased);
            row.shown = Set(None);
            row.others = Set(Vec::new());
        },
        |row| {
            row.reason = Set(EntryReason::Manual);
            row.company = Set(true);
        },
        |row| {
            row.lifted_at = Set(Some(TEST_NOW));
            row.lifted_as = Set(Some(LiftedAs::SignedUpAgain));
            row.consent_id = Set(Some(SystemIds.next()));
        },
    ];
    for change in good {
        assert_eq!(broken_rule(&txn, entry(change)).await, None);
    }

    let broken: [(Change<block::ActiveModel>, &str); 13] = [
        (
            |row| row.audience_id = Set(Some(SystemIds.next())),
            "delivery_blocks_level",
        ),
        (
            |row| row.reason = Set(EntryReason::NotThisProduct),
            "delivery_blocks_reason",
        ),
        (
            |row| {
                row.level = Set(BlockLevel::Project);
                row.reason = Set(EntryReason::Legal);
            },
            "delivery_blocks_reason",
        ),
        (|row| row.company = Set(true), "delivery_blocks_company"),
        (
            |row| {
                row.reason = Set(EntryReason::HardBounce);
                row.only_here = Set(true);
            },
            "delivery_blocks_only_here",
        ),
        (|row| row.mark = Set(vec![7; 31]), "delivery_blocks_mark"),
        (
            |row| row.reason = Set(EntryReason::Erased),
            "delivery_blocks_erased",
        ),
        (
            |row| row.note = Set(Some("x".repeat(501))),
            "delivery_blocks_words",
        ),
        (
            |row| row.origin = Set(Some("x".repeat(501))),
            "delivery_blocks_words",
        ),
        (
            |row| row.lifted_at = Set(Some(TEST_NOW)),
            "delivery_blocks_lifted",
        ),
        (
            |row| {
                row.lifted_at = Set(Some(TEST_NOW));
                row.lifted_as = Set(Some(LiftedAs::Owner));
            },
            "delivery_blocks_lifted",
        ),
        (
            |row| {
                row.lifted_at = Set(Some(TEST_NOW));
                row.lifted_as = Set(Some(LiftedAs::SignedUpAgain));
            },
            "delivery_blocks_lifted",
        ),
        (
            |row| row.lifted_why = Set(Some("By phone.".to_owned())),
            "delivery_blocks_lifted",
        ),
    ];
    for (change, rule) in broken {
        let found = broken_rule(&txn, entry(change)).await;
        assert_eq!(found.as_deref(), Some(rule));
    }
}

#[tokio::test]
async fn one_cause_is_noted_once_until_it_is_lifted() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let project = SystemIds.next();
    let first = a_block(&txn, project).insert(txn.conn()).await;
    let first = first.expect("an entry");
    let found = broken_rule(&txn, a_block(&txn, project)).await;
    assert_eq!(found.as_deref(), Some("delivery_blocks_one_a_cause"));
    let mut other_cause = a_block(&txn, project);
    other_cause.because = Set(Some("inbox.message.1".to_owned()));
    assert_eq!(broken_rule(&txn, other_cause).await, None);
    let elsewhere = a_block(&txn, SystemIds.next());
    assert_eq!(broken_rule(&txn, elsewhere).await, None);

    let mut lifted: block::ActiveModel = first.into();
    lifted.lifted_at = Set(Some(TEST_NOW));
    lifted.lifted_as = Set(Some(LiftedAs::Owner));
    lifted.lifted_by = Set(Some(By(Actor::LocalOwner)));
    lifted.lifted_why = Set(Some("They asked by phone.".to_owned()));
    lifted.update(txn.conn()).await.expect("lifted");
    assert_eq!(broken_rule(&txn, a_block(&txn, project)).await, None);
}

#[tokio::test]
async fn a_piece_of_a_list_is_taken_over_once_in_a_project() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let project = SystemIds.next();
    let first = a_piece(&txn, project).insert(txn.conn()).await;
    first.expect("a piece");
    let again = broken_rule(&txn, a_piece(&txn, project)).await;
    assert_eq!(again.as_deref(), Some("delivery_import_pieces_one_a_key"));
    let elsewhere = a_piece(&txn, SystemIds.next());
    assert_eq!(broken_rule(&txn, elsewhere).await, None);
    let mut nameless = a_piece(&txn, SystemIds.next());
    nameless.key = Set(String::new());
    let found = broken_rule(&txn, nameless).await;
    assert_eq!(found.as_deref(), Some("delivery_import_pieces_key"));
    let mut short = a_piece(&txn, SystemIds.next());
    short.lines = Set(Vec::new());
    let found = broken_rule(&txn, short).await;
    assert_eq!(found.as_deref(), Some("delivery_import_pieces_lines"));
}

#[tokio::test]
async fn a_sender_is_paused_for_as_long_as_a_reason_is_left() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let sender = a_sender(&txn, SystemIds.next()).insert(txn.conn()).await;
    let sender = sender.expect("a sender").id;
    for because in [PauseReason::Complaints, PauseReason::Domain] {
        let pause = a_pause(&txn, sender, because).insert(txn.conn()).await;
        pause.expect("a pause");
    }
    let again = a_pause(&txn, sender, PauseReason::Domain);
    let found = broken_rule(&txn, again).await;
    assert_eq!(
        found.as_deref(),
        Some("delivery_sender_pauses_one_a_reason")
    );
    let of_nobody = a_pause(&txn, SystemIds.next(), PauseReason::Login);
    let found = broken_rule(&txn, of_nobody).await;
    assert_eq!(found.as_deref(), Some("delivery_sender_pauses_sender"));

    let repaired = sender_pause::Entity::delete_many()
        .filter(sender_pause::Column::Because.eq(PauseReason::Domain))
        .exec(txn.conn())
        .await;
    assert_eq!(repaired.expect("deleted").rows_affected, 1);
    let left = sender_pause::Entity::find().all(txn.conn()).await;
    let left: Vec<PauseReason> = left
        .expect("pauses")
        .iter()
        .map(|one| one.because)
        .collect();
    assert_eq!(left, [PauseReason::Complaints]);
}

#[tokio::test]
async fn a_sender_writes_from_a_domain_of_its_project_and_its_connection() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    let domain = a_domain(&txn, SystemIds.next()).insert(txn.conn()).await;
    let domain = domain.expect("a domain");
    let sender = |change: Change<sender::ActiveModel>| {
        let mut row = from_domain(&txn, &domain);
        change(&mut row);
        row
    };
    assert_eq!(broken_rule(&txn, sender(|_| {})).await, None);
    let broken: [Change<sender::ActiveModel>; 3] = [
        |row| row.project_id = Set(SystemIds.next()),
        |row| row.account_id = Set(Some(SystemIds.next())),
        |row| row.domain_id = Set(Some(SystemIds.next())),
    ];
    for change in broken {
        let found = broken_rule(&txn, sender(change)).await;
        assert_eq!(found.as_deref(), Some("delivery_senders_domain"));
    }
}

#[tokio::test]
async fn a_domain_goes_once_no_sender_writes_from_it() {
    let (_database, cx) = running().await;
    let txn = begin(cx.db(), two_workspaces()[0].id).await;
    fill(&cx, &txn).await.expect("a row in every table");
    let attempt = txn.nested().await.expect("a transaction");
    let gone = domain::Entity::delete_many().exec(attempt.conn()).await;
    assert!(gone.is_err(), "its sender names it");
    attempt.rollback().await.expect("undone");

    let sender = sender::Entity::find().one(txn.conn()).await;
    let sender = sender.expect("an answer").expect("a sender");
    let mut deleted: sender::ActiveModel = sender.into();
    deleted.deleted_at = Set(Some(TEST_NOW));
    let found = broken_rule(&txn, deleted.clone()).await;
    assert_eq!(found.as_deref(), Some("delivery_senders_deleted"));
    deleted.domain_id = Set(None);
    let kept = deleted.update(txn.conn()).await;
    assert_eq!(kept.expect("deleted").address, "ada@example.com");
    let gone = domain::Entity::delete_many().exec(txn.conn()).await;
    assert_eq!(gone.expect("deleted").rows_affected, 1);
}

#[derive(Default)]
struct Rows(Vec<(TableName, Value)>);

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
        fill(&cx, &txn).await.expect("a row in every table");
        txn.commit().await.expect("kept");
    }
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let export = async |workspace| {
        let mut rows = Rows::default();
        let done = DeliveryPlan.export(&cx, &txn, workspace, &mut rows).await;
        done.expect("rows");
        rows.0
    };
    let of_table = |rows: &[(TableName, Value)], name: &TableName| {
        rows.iter().filter(|(table, _)| table == name).count()
    };
    let rows_in = async |table: &TableName, workspace, order| {
        let rows = page_of(&txn, table, workspace, order, 0).await;
        rows.expect("rows").len()
    };
    let rows = export(acme).await;
    let every = DeliveryPlan.tables();
    assert_eq!(every.len(), 9);
    let secrets = marks::declared().name;
    let kept_back = [secrets.clone(), BLOCK_MARKS];
    let (inside, exported): (Vec<_>, Vec<_>) =
        every.iter().partition(|table| kept_back.contains(table));
    assert_eq!(inside.len(), kept_back.len());
    for table in &exported {
        assert_eq!(of_table(&rows, table), 1, "{table}");
    }
    assert_eq!(
        rows.len(),
        exported.len(),
        "nothing of the keys and the marks"
    );
    let of_the_list = rows.iter().filter(|(table, _)| *table == BLOCKS);
    let mut of_the_list = of_the_list.map(|(_, row)| row);
    let entry = of_the_list.next().expect("an entry");
    assert_eq!(
        (&entry["shown"], &entry["mark"]),
        (&json!("tom@example.com"), &Value::Null)
    );
    let mut owners = rows.iter().map(|(_, row)| &row["workspace_id"]);
    assert!(owners.all(|owner| *owner == json!(acme.uuid())));

    let moved = DeliveryPlan.relocate(&cx, &txn, acme, birch).await;
    moved.expect("moved");
    assert_eq!(export(acme).await.len(), 0);
    let rows = export(birch).await;
    for table in &exported {
        // Whether projects are separate clients is said once for a workspace.
        let expected = if **table == CLIENTS { 1 } else { 2 };
        assert_eq!(of_table(&rows, table), expected, "{table}");
    }
    assert_eq!(rows_in(&secrets, birch, "id").await, 2);
    assert_eq!(rows_in(&BLOCK_MARKS, birch, "mark").await, 2);
    DeliveryPlan.erase(&cx, &txn, birch).await.expect("erased");
    assert_eq!(export(birch).await.len(), 0);
    assert_eq!(rows_in(&secrets, birch, "id").await, 0);
    assert_eq!(rows_in(&BLOCK_MARKS, birch, "mark").await, 0);
}
