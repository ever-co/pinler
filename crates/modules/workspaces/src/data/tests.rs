// SPDX-License-Identifier: Apache-2.0
//! The keys of a workspace are exported without their digest or text, stay where they were made when the workspace
//! moves, and are erased with their digests.

use ever_pinler_core::async_trait;
use ever_pinler_core::name::TableName;
use ever_pinler_db::Txn;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_db::workspaces;
use ever_pinler_identity_api::PersonCard;
use ever_pinler_identity_api::testing::person;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{DataPlan as _, ExportSink, Module as _, PlanError};
use ever_pinler_test_utils::TEST_NOW;
use ever_pinler_workspaces_api::KeyScope;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};

use super::KeysPlan;
use crate::WorkspacesModule;
use crate::keys::NewKey;
use crate::service::WorkspacesService;
use crate::tables::{digest, key};

#[derive(Default)]
struct Rows(Vec<(TableName, Value)>);

#[async_trait]
impl ExportSink for Rows {
    async fn row(&mut self, table: &TableName, row: Value) -> Result<(), PlanError> {
        self.0.push((table.clone(), row));
        Ok(())
    }
}

/// The workspace of every key, and of every digest.
async fn where_they_are(txn: &Txn) -> (Vec<Uuid>, Vec<Uuid>) {
    let keys = key::Entity::find().all(txn.conn()).await.expect("rows");
    let digests = digest::Entity::find().all(txn.conn()).await.expect("rows");
    let keys = keys.into_iter().map(|row| row.workspace_id).collect();
    (
        keys,
        digests.into_iter().map(|row| row.workspace_id).collect(),
    )
}

async fn issue(service: &WorkspacesService, card: &PersonCard) -> String {
    let wanted = NewKey {
        name: "Works".to_owned(),
        scope: KeyScope::Research,
        days: 90,
    };
    let (_, text) = service.issue_key(card, wanted).await.expect("a key");
    text.reveal().to_owned()
}

#[tokio::test]
async fn the_keys_stay_where_they_were_made_and_end_with_it() {
    let database = TestDatabase::migrated(WorkspacesModule.migrations()).await;
    let app = database.app().await;
    let (ada, ben) = (person(1), person(2));
    let txn = app.plain_txn().await.expect("a transaction");
    for card in [&ada, &ben] {
        let added = workspaces::add(&txn, &card.own_workspace, TEST_NOW).await;
        added.expect("an answer");
    }
    txn.commit().await.expect("kept");
    let host = TestHost::new(app);
    let cx = host.context(&WorkspacesModule);
    let service = WorkspacesService(cx.clone());
    let texts = [issue(&service, &ada).await, issue(&service, &ada).await];
    issue(&service, &ben).await;

    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let (here, there) = (ada.own_workspace.id, ben.own_workspace.id);
    let mut rows = Rows::default();
    KeysPlan
        .export(&cx, &txn, here, &mut rows)
        .await
        .expect("rows");
    assert_eq!(rows.0.len(), 2);
    let first = &rows.0[0];
    assert_eq!(first.0.as_str(), "workspaces_integration_keys");
    let expected = (
        &json!(here.uuid()),
        &json!(ada.id.uuid()),
        &json!("research"),
    );
    assert_eq!(
        (
            &first.1["workspace_id"],
            &first.1["person_id"],
            &first.1["scope"]
        ),
        expected
    );
    assert_eq!(first.1["created_at"], "2026-03-02T09:00:00Z");
    let text = Value::Array(rows.0.into_iter().map(|(_, row)| row).collect()).to_string();
    assert!(texts.iter().all(|key| !text.contains(&key[4..])), "no key");
    assert!(!text.contains("digest"), "{text}");

    let before = where_they_are(&txn).await;
    KeysPlan
        .relocate(&cx, &txn, here, there)
        .await
        .expect("moved");
    assert_eq!(
        where_they_are(&txn).await,
        before,
        "a key never acts in another workspace"
    );
    KeysPlan.erase(&cx, &txn, here).await.expect("erased");
    let left = (vec![there.uuid()], vec![there.uuid()]);
    assert_eq!(where_they_are(&txn).await, left, "the keys of another stay");
    txn.commit().await.expect("kept");
}
