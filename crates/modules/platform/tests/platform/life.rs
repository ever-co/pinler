// SPDX-License-Identifier: Apache-2.0
//! The checks of a workspace are exported, moved and erased.

use ever_pinler_core::async_trait;
use ever_pinler_core::name::TableName;
use ever_pinler_mod_platform::PlatformModule;
use ever_pinler_module_api::{ExportSink, Module, PlanError};
use ever_pinler_test_utils::two_workspaces;
use serde_json::{Value, json};

use crate::support::{RIGHT_KEY, WRONG_KEY, start};

struct Rows(Vec<Value>);

#[async_trait]
impl ExportSink for Rows {
    async fn row(&mut self, table: &TableName, row: Value) -> Result<(), PlanError> {
        assert_eq!(table.as_str(), "platform_settings_checks");
        self.0.push(row);
        Ok(())
    }
}

#[tokio::test]
async fn the_checks_go_with_their_workspace() {
    let running = start().await;
    let path = "PATCH plugins/example.search/account";
    let site = "https://search.example.com";
    let account = |token| Some(json!({ "fields": { "site": site, "token": token } }));
    running.done("owner acme", path, account(RIGHT_KEY)).await;
    running.work().await;
    let waiting = "PUT plugins/example.mail/settings";
    let settings = Some(json!({ "settings": {} }));
    running.done("owner acme", waiting, settings).await;

    let plan = PlatformModule.data_plan().expect("a plan");
    let [acme, birch] = two_workspaces().map(|workspace| workspace.id);
    let cx = running.context();
    let owner = running.database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let mut rows = Rows(Vec::new());
    plan.export(cx, &txn, acme, &mut rows).await.expect("rows");
    assert_eq!(rows.0.len(), 2);
    plan.relocate(cx, &txn, acme, birch).await.expect("moved");
    txn.commit().await.expect("kept");
    let check = async |workspace: &str, plugin: &str| {
        let caller = format!("owner {workspace}");
        running.one(&caller, "plugins", plugin).await["check"].clone()
    };
    assert_eq!(check("acme", "example.search").await, Value::Null);
    let moved = check("birch", "example.search").await;
    assert_eq!(moved["state"], "passed");
    let not_moved = check("birch", "example.mail").await;
    assert_eq!(not_moved, Value::Null, "nobody would end its waiting");

    running.done("owner acme", path, account(WRONG_KEY)).await;
    running.work().await;
    let txn = owner.txn().await.expect("a transaction");
    plan.relocate(cx, &txn, acme, birch).await.expect("moved");
    txn.commit().await.expect("kept");
    let kept = check("birch", "example.search").await;
    assert_eq!(kept["state"], "passed", "the target keeps its own");

    let txn = owner.txn().await.expect("a transaction");
    plan.erase(cx, &txn, birch).await.expect("erased");
    txn.commit().await.expect("kept");
    let left = running.rows("platform_settings_checks", "id").await;
    assert_eq!(left, Vec::<Value>::new());
}
