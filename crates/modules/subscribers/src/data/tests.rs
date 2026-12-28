// SPDX-License-Identifier: Apache-2.0
//! The audiences of a workspace and everybody in them are exported, moved and erased with it, and nothing of another
//! workspace goes along.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{Txn, page_by};
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{DataPlan as _, ExportSink, PlanError};
use ever_pinler_test_utils::two_workspaces;
use serde_json::{Value, json};

use super::{KEPT_BACK, SubscribersPlan};
use crate::SubscribersModule;
use crate::tables::tests::{add_rows, database};

/// What a workspace takes along.
const EXPORTED: [&str; 8] = [
    "subscribers_audiences",
    "subscribers_consent_texts",
    "subscribers_consent_approvals",
    "subscribers_memberships",
    "subscribers_consent_events",
    "subscribers_consent_details",
    "subscribers_signup_keys",
    "subscribers_signup_key_audiences",
];

#[derive(Default)]
pub(super) struct Rows(pub(super) Vec<(TableName, Value)>);

#[async_trait]
impl ExportSink for Rows {
    async fn row(&mut self, table: &TableName, row: Value) -> Result<(), PlanError> {
        self.0.push((table.clone(), row));
        Ok(())
    }
}

/// How many rows a workspace has in all tables, those an export leaves out too.
async fn counted(txn: &Txn, workspace: WorkspaceId) -> usize {
    let mut count = 0;
    for table in SubscribersPlan.tables() {
        let rows = page_by(txn, &table, workspace, &["workspace_id"], 0).await;
        count += rows.expect("rows").len();
    }
    count
}

#[tokio::test]
async fn the_data_goes_with_its_workspace_and_only_its_own() {
    let database = database().await;
    let [acme, birch] = two_workspaces().map(|workspace| workspace.id);
    let app = database.app().await;
    for workspace in [acme, birch] {
        let scope = TenantScope::for_workspace(workspace);
        let txn = app.tenant_txn(&scope).await.expect("a transaction");
        add_rows(&txn).await.expect("a row in every table");
        txn.commit().await.expect("kept");
    }
    let host = TestHost::new(app);
    let cx = host.context(&SubscribersModule);
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let plan = SubscribersPlan;
    let export = async |workspace| {
        let mut rows = Rows::default();
        plan.export(&cx, &txn, workspace, &mut rows)
            .await
            .expect("rows");
        rows.0
    };
    let every_table = EXPORTED.len() + KEPT_BACK.len();
    assert_eq!(plan.tables().len(), every_table);
    let rows = export(acme).await;
    let tables: Vec<&str> = rows.iter().map(|(table, _)| table.as_str()).collect();
    assert_eq!(tables, EXPORTED);
    let only_acme = rows
        .iter()
        .all(|(_, row)| row["workspace_id"] == json!(acme.uuid()));
    assert!(only_acme, "nothing of another workspace");
    assert_eq!(counted(&txn, acme).await, every_table);
    plan.relocate(&cx, &txn, acme, birch).await.expect("moved");
    assert_eq!(counted(&txn, acme).await, 0);
    // The two hold a request with the same name, and one name stands for one request.
    assert_eq!(counted(&txn, birch).await, 2 * every_table - 1);
    plan.erase(&cx, &txn, birch).await.expect("erased");
    assert_eq!(counted(&txn, birch).await, 0);
    txn.commit().await.expect("kept");
}
