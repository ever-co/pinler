// SPDX-License-Identifier: Apache-2.0

use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Probe, TestDatabase, broken_rule, remove_workspace};
use ever_pinler_db::{DbErr, TableDecl, TenantTxn};
use ever_pinler_module_api::Module as _;
use ever_pinler_test_utils::{TEST_NOW, misplaced_columns, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use time::Duration;

use super::{RoleWord, declared, digest, invitation, key, member};
use crate::WorkspacesModule;

async fn database() -> TestDatabase {
    TestDatabase::migrated(WorkspacesModule.migrations()).await
}

async fn begin(database: &TestDatabase) -> TenantTxn {
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = database.app().await.tenant_txn(&scope).await;
    txn.expect("a transaction")
}

/// Bytes nobody else has.
fn a_digest() -> Vec<u8> {
    let [first, second] = [SystemIds.next(), SystemIds.next()];
    [first.into_bytes(), second.into_bytes()].concat()
}

fn a_member(txn: &TenantTxn) -> member::ActiveModel {
    member::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        person_id: Set(SystemIds.next()),
        role: Set(RoleWord::Editor),
        invited_by: Set(None),
        created_at: Set(TEST_NOW),
    }
}

fn an_invitation(txn: &TenantTxn) -> invitation::ActiveModel {
    invitation::ActiveModel {
        id: Set(SystemIds.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        role: Set(RoleWord::Viewer),
        token_digest: Set(a_digest()),
        created_by: Set(Some(SystemIds.next())),
        created_at: Set(TEST_NOW),
        ends_at: Set(TEST_NOW + Duration::days(7)),
        accepted_by: Set(None),
        accepted_at: Set(None),
        revoked_at: Set(None),
    }
}

fn a_key(txn: &TenantTxn) -> key::ActiveModel {
    key::ActiveModel {
        id: Set(SystemIds.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        person_id: Set(SystemIds.next()),
        name: Set("Weekly report".to_owned()),
        scope: Set(key::ScopeWord::Read),
        created_at: Set(TEST_NOW),
        ends_at: Set(TEST_NOW + Duration::days(90)),
        revoked_at: Set(None),
        approval_by: Set(None),
    }
}

fn its_digest(key: &key::Model) -> digest::ActiveModel {
    digest::ActiveModel {
        digest: Set(a_digest()),
        key_id: Set(key.id),
        workspace_id: Set(key.workspace_id),
        person_id: Set(key.person_id),
    }
}

async fn add_a_key(txn: &TenantTxn) -> Result<key::Model, DbErr> {
    let key = a_key(txn).insert(txn.conn()).await?;
    its_digest(&key).insert(txn.conn()).await?;
    Ok(key)
}

#[tokio::test]
async fn no_workspace_sees_the_keys_of_another() {
    let database = database().await;
    let fill = async |txn: &TenantTxn| add_a_key(txn).await.map(drop);
    Probe::start(&database, fill).await.expect("no leak");
}

#[tokio::test]
async fn a_digest_goes_with_its_key() {
    let database = database().await;
    let txn = begin(&database).await;
    let key = add_a_key(&txn).await.expect("a key");
    key.delete(txn.conn()).await.expect("an answer");
    let left = digest::Entity::find().count(txn.conn()).await;
    assert_eq!(left.expect("a number"), 0);
}

#[tokio::test]
async fn members_and_invitations_go_with_their_workspace() {
    let database = database().await;
    let app = database.app().await;
    let [gone, kept] = two_workspaces().map(|one| one.id);
    for workspace in [gone, kept] {
        let scope = TenantScope::for_workspace(workspace);
        let txn = app.tenant_txn(&scope).await.expect("a transaction");
        a_member(&txn).insert(txn.conn()).await.expect("a member");
        let invited = an_invitation(&txn).insert(txn.conn()).await;
        invited.expect("an invitation");
        txn.commit().await.expect("what was done is kept");
    }
    let txn = database.owner().await.txn().await.expect("a transaction");
    remove_workspace(&txn, gone)
        .await
        .expect("nothing in the way");
    let members = member::Entity::find().all(txn.conn()).await;
    let members = members.expect("the members");
    let invitations = invitation::Entity::find().all(txn.conn()).await;
    let invitations = invitations.expect("the invitations");
    let left: Vec<_> = members.iter().map(|one| one.workspace_id).collect();
    assert_eq!(left, [kept.uuid()]);
    let left: Vec<_> = invitations.iter().map(|one| one.workspace_id).collect();
    assert_eq!(left, [kept.uuid()]);
}

#[tokio::test]
async fn somebody_joins_a_workspace_once() {
    let database = database().await;
    let txn = begin(&database).await;
    let joined = a_member(&txn);
    assert_eq!(broken_rule(&txn, joined.clone()).await, None);
    joined.clone().insert(txn.conn()).await.expect("a member");
    let again = broken_rule(&txn, joined).await;
    assert_eq!(again.as_deref(), Some("workspaces_members_pkey"));
}

#[tokio::test]
async fn the_database_refuses_what_is_no_invitation() {
    let database = database().await;
    let txn = begin(&database).await;
    let with = |change: fn(&mut invitation::ActiveModel)| {
        let mut row = an_invitation(&txn);
        change(&mut row);
        row
    };
    let cases = [
        (with(|_| {}), None),
        (
            with(|row| row.token_digest = Set(vec![7; 31])),
            Some("digest"),
        ),
        (with(|row| row.ends_at = Set(TEST_NOW)), Some("end")),
        (
            with(|row| {
                row.accepted_at = Set(Some(TEST_NOW));
                row.revoked_at = Set(Some(TEST_NOW));
            }),
            Some("end"),
        ),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        let rule = rule.map(|one| format!("workspaces_invitations_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{shown}");
    }
}

#[tokio::test]
async fn the_database_refuses_what_is_no_key() {
    let database = database().await;
    let txn = begin(&database).await;
    let with = |change: fn(&mut key::ActiveModel)| {
        let mut row = a_key(&txn);
        change(&mut row);
        row
    };
    let cases = [
        (with(|_| {}), None),
        (with(|row| row.name = Set("a".repeat(80))), None),
        (with(|row| row.name = Set(String::new())), Some("name")),
        (with(|row| row.name = Set("a".repeat(81))), Some("name")),
        (with(|row| row.ends_at = Set(TEST_NOW)), Some("end")),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        let rule = rule.map(|one| format!("workspaces_integration_keys_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{shown}");
    }
    let key = a_key(&txn).insert(txn.conn()).await.expect("a key");
    let short = digest::ActiveModel {
        digest: Set(vec![7; 31]),
        ..its_digest(&key)
    };
    let rule = broken_rule(&txn, short).await;
    assert_eq!(rule.as_deref(), Some("workspaces_key_digests_digest"));
}

#[test]
fn every_old_column_has_its_place() {
    let places = [
        (
            "workspace_members.tenant",
            "workspaces_members.workspace_id",
        ),
        ("workspace_members.user_id", "workspaces_members.person_id"),
        ("workspace_members.role", "workspaces_members.role"),
        (
            "workspace_members.invited_by",
            "workspaces_members.invited_by",
        ),
        (
            "workspace_members.created_at",
            "workspaces_members.created_at",
        ),
        ("workspace_invitations.id", "workspaces_invitations.id"),
        (
            "workspace_invitations.tenant",
            "workspaces_invitations.workspace_id",
        ),
        ("workspace_invitations.role", "workspaces_invitations.role"),
        (
            "workspace_invitations.token_hash",
            "workspaces_invitations.token_digest",
        ),
        (
            "workspace_invitations.created_by",
            "workspaces_invitations.created_by",
        ),
        (
            "workspace_invitations.created_at",
            "workspaces_invitations.created_at",
        ),
        (
            "workspace_invitations.expires_at",
            "workspaces_invitations.ends_at",
        ),
        (
            "workspace_invitations.accepted_by",
            "workspaces_invitations.accepted_by",
        ),
        (
            "workspace_invitations.accepted_at",
            "workspaces_invitations.accepted_at",
        ),
        (
            "workspace_invitations.revoked_at",
            "workspaces_invitations.revoked_at",
        ),
        (
            "account_integration_keys.id",
            "workspaces_integration_keys.id",
        ),
        (
            "account_integration_keys.user_id",
            "workspaces_integration_keys.person_id",
        ),
        (
            "account_integration_keys.tenant",
            "workspaces_integration_keys.workspace_id",
        ),
        (
            "account_integration_keys.name",
            "workspaces_integration_keys.name",
        ),
        (
            "account_integration_keys.scope",
            "workspaces_integration_keys.scope",
        ),
        (
            "account_integration_keys.digest",
            "workspaces_key_digests.digest",
        ),
        (
            "account_integration_keys.created_at",
            "workspaces_integration_keys.created_at",
        ),
        (
            "account_integration_keys.expires_at",
            "workspaces_integration_keys.ends_at",
        ),
        (
            "account_integration_keys.revoked_at",
            "workspaces_integration_keys.revoked_at",
        ),
    ];
    let old = [
        "workspace_members",
        "workspace_invitations",
        "account_integration_keys",
    ];
    let new: Vec<_> = declared()
        .iter()
        .flat_map(TableDecl::column_names)
        .collect();
    assert_eq!(misplaced_columns(&old, &places, &new), Vec::<String>::new());
}
