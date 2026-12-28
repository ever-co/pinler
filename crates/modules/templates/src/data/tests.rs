// SPDX-License-Identifier: Apache-2.0
//! The texts of a workspace are exported, moved and erased with it, saved versions and approvals too, and nothing of
//! another workspace goes along.

use ever_pinler_core::async_trait;
use ever_pinler_core::name::TableName;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{DataPlan as _, ExportSink, PlanError};
use ever_pinler_test_utils::two_workspaces;
use serde_json::{Value, json};

use super::TemplatesPlan;
use crate::TemplatesModule;
use crate::tables::tests::{add_rows, database};

const TABLES: [&str; 7] = [
    "templates_items",
    "templates_texts",
    "templates_versions",
    "templates_version_pictures",
    "templates_approvals",
    "templates_links",
    "templates_link_counts",
];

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
        add_rows(&txn).await.expect("a row in every table");
        txn.commit().await.expect("kept");
    }
    let host = TestHost::new(app);
    let cx = host.context(&TemplatesModule);
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let plan = TemplatesPlan;
    let export = async |workspace| {
        let mut rows = Rows::default();
        plan.export(&cx, &txn, workspace, &mut rows)
            .await
            .expect("rows");
        rows.0
    };
    let rows = export(acme).await;
    let tables: Vec<&str> = rows.iter().map(|(table, _)| table.as_str()).collect();
    assert_eq!(tables, TABLES);
    let only_acme = rows
        .iter()
        .all(|(_, row)| row["workspace_id"] == json!(acme.uuid()));
    assert!(only_acme, "nothing of another workspace");
    plan.relocate(&cx, &txn, acme, birch).await.expect("moved");
    assert_eq!(export(acme).await.len(), 0);
    // The tries of the last hour stay behind.
    assert_eq!(export(birch).await.len(), 2 * TABLES.len() - 1);
    plan.erase(&cx, &txn, birch).await.expect("erased");
    assert_eq!(export(birch).await.len(), 0);
    txn.commit().await.expect("kept");
}
