// SPDX-License-Identifier: Apache-2.0
//! What the tables hold and refuse, and that no workspace sees or takes along the rows of another.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::name::TableName;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Probe, TestDatabase, broken_rule};
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{DataPlan as _, ExportSink, Module as _, PlanError};
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};

use super::kinds::{PageState, ProspectState};
use super::pitch::Checks;
use super::prospect::{Contacts, LatestReading, Reasons};
use super::settings::SavedSender;
use super::thread::Requests;
use super::{declared, page_check, pitch, prospect, question_set, reply, settings, thread};
use crate::MentionsModule;
use crate::data::MentionsPlan;
use crate::domain::pitches::kinds::{PitchKind, PitchOrigin, PitchState, SendRoute};
use crate::domain::pitches::message::Sender;
use crate::domain::reasons::{Reading, Reason, ReasonKind};
use crate::domain::threads::kinds::{PitchPurpose, ReplyOrigin, ThreadState};

async fn database() -> TestDatabase {
    TestDatabase::migrated(MentionsModule.migrations()).await
}

fn a_list(txn: &TenantTxn) -> question_set::ActiveModel {
    question_set::ActiveModel {
        project_id: Set(SystemIds.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        revision: Set(1),
        questions: Set(vec!["Which salon app is best?".to_owned()]),
        competitors: Set(vec!["rival.example".to_owned()]),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

fn a_reading(txn: &TenantTxn) -> page_check::ActiveModel {
    page_check::ActiveModel {
        id: Set(SystemIds.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(SystemIds.next()),
        page_id: Set("a1".repeat(32)),
        url: Set("https://lists.example.net/top".to_owned()),
        state: Set(PageState::Found),
        links_product: Set(true),
        mentions_product: Set(true),
        competitors_linked: Set(vec!["rival.example".to_owned()]),
        competitors_mentioned: Set(Vec::new()),
        checked_at: Set(TEST_NOW),
    }
}

fn some_settings(txn: &TenantTxn) -> settings::ActiveModel {
    settings::ActiveModel {
        project_id: Set(SystemIds.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        targeting_revision: Set(1),
        skip_reasons: Set(vec!["cited".to_owned()]),
        languages: Set(vec!["en".to_owned()]),
        blocked_sites: Set(vec!["example.org".to_owned()]),
        sender: Set(Some(SavedSender(Sender {
            name: "Marie Laurent".to_owned(),
            company: None,
            postal_address: None,
            opt_out: None,
        }))),
        follow_up_days: Set(5),
        follow_up_limit: Set(2),
        changed_at: Set(Some(TEST_NOW)),
        created_at: Set(TEST_NOW),
    }
}

fn a_prospect(txn: &TenantTxn) -> prospect::ActiveModel {
    let reason = Reason {
        kind: ReasonKind::Imported,
        detail: "Added by hand".to_owned(),
        run_id: None,
        observation: None,
        subject: None,
    };
    let reading = Reading {
        state: PageState::Gone,
        links_product: false,
        mentions_product: false,
        competitors_linked: Vec::new(),
        competitors_mentioned: Vec::new(),
        language: None,
        checked_at: TEST_NOW,
    };
    prospect::ActiveModel {
        id: Set(SystemIds.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(SystemIds.next()),
        address: Set("https://lists.example.net/top".to_owned()),
        address_key: Set("b2".repeat(32)),
        host: Set("lists.example.net".to_owned()),
        title: Set(None),
        state: Set(ProspectState::Open),
        skip_reason: Set(None),
        reasons: Set(Reasons(vec![reason])),
        reason_kinds: Set(vec!["imported".to_owned()]),
        reason_count: Set(1),
        reading: Set(Some(LatestReading(reading))),
        contacts: Set(Some(Contacts::default())),
        contacts_state: Set(Some(PageState::Gone)),
        contacts_checked_at: Set(Some(TEST_NOW)),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

/// A thread with the person who runs a page.
fn a_thread(txn: &TenantTxn, prospect: Uuid) -> thread::ActiveModel {
    thread::ActiveModel {
        id: Set(SystemIds.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(SystemIds.next()),
        prospect_id: Set(prospect),
        recipient: Set(None),
        recipient_name: Set(None),
        state: Set(ThreadState::Sent),
        reasons: Set(Requests::default()),
        follow_ups_sent: Set(0),
        last_outgoing_at: Set(Some(TEST_NOW)),
        last_incoming_at: Set(None),
        note: Set(None),
        placement_url: Set(None),
        placement_checked_at: Set(None),
        placement_problem: Set(None),
        placement_round_at: Set(None),
        revision: Set(1),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

/// What the other side wrote in a thread.
fn a_reply(txn: &TenantTxn, thread: Uuid) -> reply::ActiveModel {
    reply::ActiveModel {
        id: Set(SystemIds.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(SystemIds.next()),
        thread_id: Set(thread),
        text: Set("Thanks, we will have a look.".to_owned()),
        received_at: Set(TEST_NOW),
        origin: Set(ReplyOrigin::Person),
        requests: Set(Requests::default()),
        created_at: Set(TEST_NOW),
    }
}

/// An empty draft.
fn a_pitch(txn: &TenantTxn, prospect: Uuid) -> pitch::ActiveModel {
    pitch::ActiveModel {
        id: Set(SystemIds.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(SystemIds.next()),
        prospect_id: Set(prospect),
        thread_id: Set(None),
        kind: Set(PitchKind::AddToList),
        purpose: Set(PitchPurpose::Pitch),
        state: Set(PitchState::Draft),
        recipient: Set(None),
        recipient_name: Set(None),
        target_url: Set("https://chairbook.example.com/".to_owned()),
        subject: Set(String::new()),
        body: Set(String::new()),
        footer: Set(String::new()),
        page_text: Set(None),
        consent_region: Set(None),
        checks: Set(Checks::default()),
        content_hash: Set("c3".repeat(32)),
        approved_hash: Set(None),
        approved_at: Set(None),
        revision: Set(1),
        origin: Set(PitchOrigin::Person),
        writing: Set(None),
        sent_at: Set(None),
        sent_via: Set(None),
        sent_note: Set(None),
        skip_reason: Set(None),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

/// The same pitch as a person approved it.
fn approved(mut row: pitch::ActiveModel) -> pitch::ActiveModel {
    row.state = Set(PitchState::Approved);
    row.approved_hash = Set(row.content_hash.clone().take());
    row.approved_at = Set(Some(TEST_NOW));
    row
}

/// One row in every table.
async fn fill(txn: &TenantTxn) -> Result<(), DbErr> {
    question_set::Entity::insert(a_list(txn))
        .exec_without_returning(txn.conn())
        .await?;
    page_check::Entity::insert(a_reading(txn))
        .exec_without_returning(txn.conn())
        .await?;
    settings::Entity::insert(some_settings(txn))
        .exec_without_returning(txn.conn())
        .await?;
    let prospect = prospect::Entity::insert(a_prospect(txn))
        .exec_with_returning(txn.conn())
        .await?;
    let thread = thread::Entity::insert(a_thread(txn, prospect.id))
        .exec_with_returning(txn.conn())
        .await?;
    pitch::Entity::insert(a_pitch(txn, prospect.id))
        .exec_without_returning(txn.conn())
        .await?;
    reply::Entity::insert(a_reply(txn, thread.id))
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

#[tokio::test]
async fn no_workspace_sees_the_rows_of_another() {
    let database = database().await;
    Probe::start(&database, fill).await.expect("no leak");
}

#[tokio::test]
async fn the_database_refuses_a_list_or_a_reading_that_is_none() {
    let database = database().await;
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = database.app().await.tenant_txn(&scope).await;
    let txn = txn.expect("a transaction");
    let list = |change: fn(&mut question_set::ActiveModel)| {
        let mut row = a_list(&txn);
        change(&mut row);
        row
    };
    let many = |count: usize| Set(vec!["x".to_owned(); count]);
    assert_eq!(broken_rule(&txn, list(|_| {})).await, None);
    let none_yet = list(|row| row.revision = Set(0));
    let rule = broken_rule(&txn, none_yet).await;
    assert_eq!(rule.as_deref(), Some("mentions_question_sets_revision"));
    let mut row = a_list(&txn);
    row.questions = many(50);
    row.competitors = many(10);
    assert_eq!(broken_rule(&txn, row.clone()).await, None);
    row.questions = many(51);
    let rule = broken_rule(&txn, row.clone()).await;
    assert_eq!(rule.as_deref(), Some("mentions_question_sets_questions"));
    row.questions = many(50);
    row.competitors = many(11);
    let rule = broken_rule(&txn, row).await;
    assert_eq!(rule.as_deref(), Some("mentions_question_sets_competitors"));

    assert_eq!(broken_rule(&txn, a_reading(&txn)).await, None);
    let mut row = a_reading(&txn);
    row.page_id = Set("A1".repeat(32));
    let rule = broken_rule(&txn, row).await;
    assert_eq!(rule.as_deref(), Some("mentions_page_checks_page_id"));
}

#[tokio::test]
async fn the_database_refuses_settings_or_a_prospect_that_are_none() {
    let database = database().await;
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = database.app().await.tenant_txn(&scope).await;
    let txn = txn.expect("a transaction");
    let many = |count: usize| Set(vec!["x".to_owned(); count]);
    let mut full = some_settings(&txn);
    full.languages = many(20);
    full.blocked_sites = many(500);
    assert_eq!(broken_rule(&txn, full).await, None);
    let mut row = some_settings(&txn);
    row.targeting_revision = Set(-1);
    let rule = broken_rule(&txn, row).await;
    assert_eq!(rule.as_deref(), Some("mentions_settings_revision"));
    let mut row = some_settings(&txn);
    row.languages = many(21);
    let rule = broken_rule(&txn, row).await;
    assert_eq!(rule.as_deref(), Some("mentions_settings_languages"));
    let mut row = some_settings(&txn);
    row.blocked_sites = many(501);
    let rule = broken_rule(&txn, row).await;
    assert_eq!(rule.as_deref(), Some("mentions_settings_blocked_sites"));
    for days in [1, 31] {
        let mut row = some_settings(&txn);
        row.follow_up_days = Set(days);
        let rule = broken_rule(&txn, row).await;
        assert_eq!(rule.as_deref(), Some("mentions_settings_follow_up_days"));
    }
    for most in [-1, 3] {
        let mut row = some_settings(&txn);
        row.follow_up_limit = Set(most);
        let rule = broken_rule(&txn, row).await;
        assert_eq!(rule.as_deref(), Some("mentions_settings_follow_up_limit"));
    }

    let row = a_prospect(&txn);
    assert_eq!(broken_rule(&txn, row.clone()).await, None);
    let mut silent = row.clone();
    silent.state = Set(ProspectState::Skipped);
    let mut open = row.clone();
    open.skip_reason = Set(Some("Not about salons".to_owned()));
    for row in [silent, open] {
        let rule = broken_rule(&txn, row).await;
        assert_eq!(rule.as_deref(), Some("mentions_prospects_skip_reason"));
    }
    let mut row = row;
    row.reason_count = Set(2);
    let rule = broken_rule(&txn, row).await;
    assert_eq!(rule.as_deref(), Some("mentions_prospects_reason_count"));
}

#[tokio::test]
async fn the_database_refuses_an_approval_of_another_text() {
    let database = database().await;
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = database.app().await.tenant_txn(&scope).await;
    let txn = txn.expect("a transaction");
    let page = prospect::Entity::insert(a_prospect(&txn));
    let page = page.exec_with_returning(txn.conn()).await.expect("a page");
    let draft = || a_pitch(&txn, page.id);
    assert_eq!(broken_rule(&txn, draft()).await, None);

    let mut unsaid = draft();
    unsaid.state = Set(PitchState::Approved);
    let mut another = approved(draft());
    another.approved_hash = Set(Some("d4".repeat(32)));
    let mut sent = another.clone();
    sent.state = Set(PitchState::Sent);
    sent.sent_at = Set(Some(TEST_NOW));
    sent.sent_via = Set(Some(SendRoute::Copy));
    for row in [unsaid, another, sent] {
        let rule = broken_rule(&txn, row).await;
        assert_eq!(rule.as_deref(), Some("mentions_pitches_approval"));
    }
    let mut row = approved(draft());
    row.state = Set(PitchState::Draft);
    let rule = broken_rule(&txn, row).await;
    assert_eq!(rule.as_deref(), Some("mentions_pitches_draft"));

    let open = pitch::Entity::insert(approved(draft()));
    open.exec_without_returning(txn.conn())
        .await
        .expect("one open pitch");
    let rule = broken_rule(&txn, draft()).await;
    assert_eq!(rule.as_deref(), Some("mentions_pitches_one_open"));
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
    let database = database().await;
    let [acme, birch] = two_workspaces().map(|workspace| workspace.id);
    let app = database.app().await;
    for workspace in [acme, birch] {
        let scope = TenantScope::for_workspace(workspace);
        let txn = app.tenant_txn(&scope).await.expect("a transaction");
        fill(&txn).await.expect("a row in every table");
        txn.commit().await.expect("kept");
    }
    let host = TestHost::new(app);
    let cx = host.context(&MentionsModule);
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let plan = MentionsPlan;
    let export = async |workspace| {
        let mut rows = Rows::default();
        let done = plan.export(&cx, &txn, workspace, &mut rows).await;
        done.expect("rows");
        rows.0
    };
    let rows = export(acme).await;
    let exported: Vec<&TableName> = rows.iter().map(|(table, _)| table).collect();
    let every: Vec<TableName> = declared().into_iter().map(|table| table.name).collect();
    assert_eq!(exported, every.iter().collect::<Vec<_>>());
    let mut owners = rows.iter().map(|(_, row)| &row["workspace_id"]);
    assert!(owners.all(|owner| *owner == json!(acme.uuid())));
    plan.relocate(&cx, &txn, acme, birch).await.expect("moved");
    assert_eq!(export(acme).await.len(), 0);
    assert_eq!(export(birch).await.len(), 2 * every.len());
    plan.erase(&cx, &txn, birch).await.expect("erased");
    assert_eq!(export(birch).await.len(), 0);
    txn.commit().await.expect("kept");
}
