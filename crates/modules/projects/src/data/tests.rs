// SPDX-License-Identifier: Apache-2.0
//! The projects of a workspace are exported without the token of their proof, moved, and erased with what stands
//! beside them.

use ever_pinler_core::async_trait;
use ever_pinler_core::name::TableName;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::Txn;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{DataPlan as _, ExportSink, Module as _, PlanError};
use ever_pinler_test_utils::two_workspaces;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};

use super::ProjectsPlan;
use crate::ProjectsModule;
use crate::tables::tests::add_one_of_each;
use crate::tables::{index, ownership, problem, project};

#[derive(Default)]
struct Rows(Vec<(TableName, Value)>);

#[async_trait]
impl ExportSink for Rows {
    async fn row(&mut self, table: &TableName, row: Value) -> Result<(), PlanError> {
        self.0.push((table.clone(), row));
        Ok(())
    }
}

/// The workspace of every row, table by table: projects, their index, proofs, problems.
async fn where_they_are(txn: &Txn) -> [Vec<Uuid>; 4] {
    let conn = txn.conn();
    let projects = project::Entity::find().all(conn).await.expect("rows");
    let index = index::Entity::find().all(conn).await.expect("rows");
    let proofs = ownership::Entity::find().all(conn).await.expect("rows");
    let problems = problem::Entity::find().all(conn).await.expect("rows");
    [
        projects.into_iter().map(|row| row.workspace_id).collect(),
        index.into_iter().map(|row| row.workspace_id).collect(),
        proofs.into_iter().map(|row| row.workspace_id).collect(),
        problems.into_iter().map(|row| row.workspace_id).collect(),
    ]
}

#[tokio::test]
async fn the_projects_go_with_their_workspace_and_their_tokens_stay_home() {
    let database = TestDatabase::migrated(ProjectsModule.migrations()).await;
    let [acme, birch] = two_workspaces().map(|workspace| workspace.id);
    let app = database.app().await;
    for workspace in [acme, acme, birch] {
        let scope = TenantScope::for_workspace(workspace);
        let txn = app.tenant_txn(&scope).await.expect("a transaction");
        add_one_of_each(&txn).await.expect("a project");
        txn.commit().await.expect("kept");
    }
    let host = TestHost::new(app);
    let cx = host.context(&ProjectsModule);
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");

    let mut rows = Rows::default();
    let plan = ProjectsPlan;
    plan.export(&cx, &txn, acme, &mut rows).await.expect("rows");
    let tables: Vec<&str> = rows.0.iter().map(|(table, _)| table.as_str()).collect();
    let expected = [
        "projects_projects",
        "projects_ownership",
        "projects_ownership_problems",
    ];
    assert_eq!(tables, expected.map(|table| [table; 2]).concat());
    let acme_rows = rows
        .0
        .iter()
        .all(|(_, row)| row["workspace_id"] == json!(acme.uuid()));
    assert!(acme_rows, "nothing of another workspace");
    let proof = &rows.0[2].1;
    assert_eq!(
        (&proof["method"], &proof["proven_at"]),
        (&json!("dns"), &json!("2026-03-02T09:00:00Z"))
    );
    let text = Value::Array(rows.0.into_iter().map(|(_, row)| row).collect()).to_string();
    assert!(!text.contains("made-up_token"), "{text}");

    plan.relocate(&cx, &txn, acme, birch).await.expect("moved");
    let everywhere = where_they_are(&txn).await;
    assert_eq!(everywhere, [(); 4].map(|()| vec![birch.uuid(); 3]));
    plan.erase(&cx, &txn, birch).await.expect("erased");
    assert_eq!(
        where_they_are(&txn).await,
        [(); 4].map(|()| Vec::<Uuid>::new())
    );
    txn.commit().await.expect("kept");
}
