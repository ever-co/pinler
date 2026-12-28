// SPDX-License-Identifier: Apache-2.0
//! What the tables hold and refuse, and that no workspace sees the rules or alerts of another.

use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Probe, TestDatabase, broken_rule};
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::Module as _;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;

use super::{Delivery, enabled, entry, rule};
use crate::AlertsModule;
use crate::rules::{self, Wanted};

pub(crate) async fn database() -> TestDatabase {
    TestDatabase::migrated(
        AlertsModule::new(ever_pinler_module_api::AlertKinds::default()).migrations(),
    )
    .await
}

pub(crate) async fn first_workspace(database: &TestDatabase) -> TenantTxn {
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = database.app().await.tenant_txn(&scope).await;
    txn.expect("a transaction")
}

/// An enabled rule of a new project to the inbox.
pub(crate) async fn add_rule(txn: &TenantTxn, kind: &str) -> Result<rule::Model, DbErr> {
    let wanted = Wanted {
        id: SystemIds.next(),
        project: SystemIds.next(),
        kind,
        channel: "inbox",
        now: TEST_NOW,
    };
    rules::create(txn, wanted).await
}

/// An alert of a rule, delivered to the inbox.
pub(crate) fn an_alert(rule: &rule::Model) -> entry::ActiveModel {
    entry::ActiveModel {
        id: Set(SystemIds.next()),
        project_id: Set(rule.project_id),
        rule_id: Set(rule.id),
        event_id: Set(SystemIds.next()),
        run_id: Set(Some(SystemIds.next())),
        earlier_run_id: Set(None),
        kind: Set(rule.kind.clone()),
        channel: Set(rule.channel.clone()),
        previous_position: Set(None),
        current_position: Set(None),
        observed_at: Set(TEST_NOW),
        read_at: Set(None),
        delivery: Set(Delivery::Delivered),
        attempts: Set(0),
        delivered_at: Set(Some(TEST_NOW)),
        person_id: Set(None),
        details: Set(None),
        workspace_id: Set(rule.workspace_id),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

/// A rule with an alert.
pub(crate) async fn add_rows(txn: &TenantTxn) -> Result<rule::Model, DbErr> {
    let rule = add_rule(txn, "listing-removed").await?;
    entry::Entity::insert(an_alert(&rule))
        .exec_without_returning(txn.conn())
        .await?;
    Ok(rule)
}

#[tokio::test]
async fn no_workspace_sees_the_rules_or_alerts_of_another() {
    let database = database().await;
    let fill = async |txn: &TenantTxn| add_rows(txn).await.map(drop);
    Probe::start(&database, fill).await.expect("no leak");
}

#[tokio::test]
async fn the_database_refuses_an_alert_that_is_none() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let rule = add_rule(&txn, "listing-removed").await.expect("a rule");
    let with = |change: fn(&mut entry::ActiveModel)| {
        let mut row = an_alert(&rule);
        change(&mut row);
        row
    };
    let moved = |row: &mut entry::ActiveModel| {
        row.earlier_run_id = Set(Some(Uuid::from_u128(1)));
        row.previous_position = Set(Some(3));
        row.current_position = Set(Some(7));
    };
    let cases = [
        (with(|_| {}), None),
        (with(moved), None),
        (
            with(|row| row.kind = Set("Listing removed".to_owned())),
            Some("kind"),
        ),
        (
            with(|row| row.channel = Set(String::new())),
            Some("channel"),
        ),
        (with(|row| row.attempts = Set(4)), Some("attempts")),
        (with(|row| row.attempts = Set(-1)), Some("attempts")),
        (
            with(|row| row.previous_position = Set(Some(3))),
            Some("positions"),
        ),
        (
            with(|row| {
                row.earlier_run_id = Set(Some(Uuid::from_u128(1)));
                row.previous_position = Set(Some(0));
                row.current_position = Set(Some(7));
            }),
            Some("previous_position"),
        ),
        (
            with(|row| row.delivery = Set(Delivery::Queued)),
            Some("delivered_at"),
        ),
        (
            with(|row| row.delivered_at = Set(None)),
            Some("delivered_at"),
        ),
        (
            with(|row| row.delivery = Set(Delivery::PartlyDelivered)),
            None,
        ),
        (
            with(|row| {
                row.delivery = Set(Delivery::PartlyDelivered);
                row.delivered_at = Set(None);
            }),
            Some("delivered_at"),
        ),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        let rule = rule.map(|one| format!("alerts_entries_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{shown}");
    }
}

/// How many rules the list of enabled rules holds.
async fn listed(txn: &TenantTxn) -> usize {
    enabled::Entity::find()
        .all(txn.conn())
        .await
        .expect("the list")
        .len()
}

#[tokio::test]
async fn a_rule_is_kept_once_and_the_list_of_enabled_rules_follows_it() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let first = add_rule(&txn, "listing-removed").await.expect("a rule");
    let again = Wanted {
        id: SystemIds.next(),
        project: first.project_id,
        kind: "listing-removed",
        channel: "inbox",
        now: TEST_NOW,
    };
    let same = rules::create(&txn, again).await.expect("the same rule");
    assert_eq!(same, first);
    assert_eq!(listed(&txn).await, 1);
    let paused = rules::set_enabled(&txn, first, false, TEST_NOW)
        .await
        .expect("paused");
    assert!(!paused.enabled);
    assert_eq!(listed(&txn).await, 0);
    rules::set_enabled(&txn, paused, true, TEST_NOW)
        .await
        .expect("enabled");
    assert_eq!(listed(&txn).await, 1);
}
