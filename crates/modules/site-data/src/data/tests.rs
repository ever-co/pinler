// SPDX-License-Identifier: Apache-2.0
//! The data of a workspace is exported table by table, moved, and erased, and nothing of another workspace goes along.

use ever_pinler_core::async_trait;
use ever_pinler_core::name::TableName;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TableDecl;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{DataPlan as _, ExportSink, PlanError};
use ever_pinler_test_utils::two_workspaces;
use serde_json::{Value, json};

use super::{BUDGET, SiteDataPlan};
use crate::SiteDataModule;
use crate::tables::declared;
use crate::tables::tests::{add_rows, database};

#[derive(Default)]
struct Rows(Vec<(TableName, Value)>);

#[async_trait]
impl ExportSink for Rows {
    async fn row(&mut self, table: &TableName, row: Value) -> Result<(), PlanError> {
        self.0.push((table.clone(), row));
        Ok(())
    }
}

#[test]
fn the_plan_covers_every_table() {
    let planned: Vec<_> = SiteDataPlan
        .tables()
        .iter()
        .map(ToString::to_string)
        .collect();
    let declared: Vec<_> = declared()
        .iter()
        .map(|table: &TableDecl| table.name.to_string())
        .collect();
    assert_eq!(planned, declared);
}

#[tokio::test]
async fn the_data_goes_with_its_workspace_and_only_its_own() {
    let database = database().await;
    let [acme, birch] = two_workspaces().map(|workspace| workspace.id);
    let app = database.app().await;
    for workspace in [acme, acme, birch] {
        let scope = TenantScope::for_workspace(workspace);
        let txn = app.tenant_txn(&scope).await.expect("a transaction");
        add_rows(&txn).await.expect("the rows");
        txn.commit().await.expect("kept");
    }
    let host = TestHost::new(app);
    let cx = host.context(&SiteDataModule);
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let plan = SiteDataPlan;
    let export = async |workspace| {
        let mut rows = Rows::default();
        plan.export(&cx, &txn, workspace, &mut rows)
            .await
            .expect("rows");
        rows.0
    };

    let rows = export(acme).await;
    let tables: Vec<String> = rows.iter().map(|(table, _)| table.to_string()).collect();
    let expected: Vec<String> = plan
        .tables()
        .iter()
        .flat_map(|table| {
            let count = if *table == BUDGET { 1 } else { 2 };
            vec![table.to_string(); count]
        })
        .collect();
    assert_eq!(tables, expected);
    let only_acme = rows
        .iter()
        .all(|(_, row)| row["workspace_id"] == json!(acme.uuid()));
    assert!(only_acme, "nothing of another workspace");
    let connection = &rows[0].1;
    assert_eq!(
        (&connection["property"], &connection["state"]),
        (&json!("sc-domain:example.com"), &json!("ready"))
    );

    plan.relocate(&cx, &txn, acme, birch).await.expect("moved");
    assert_eq!(export(acme).await.len(), 0);
    let moved = export(birch).await;
    assert_eq!(moved.len(), (rows.len() - 1) * 3 / 2 + 1);
    let budget = moved
        .iter()
        .find(|(table, _)| *table == BUDGET)
        .expect("one budget");
    assert_eq!(budget.1["daily_cents"], json!(5));
    assert_eq!(budget.1["spent_micros"], json!(750));
    plan.erase(&cx, &txn, birch).await.expect("erased");
    assert_eq!(export(birch).await.len(), 0);
    txn.commit().await.expect("kept");
}
