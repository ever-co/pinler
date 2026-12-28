// SPDX-License-Identifier: Apache-2.0
//! Each role of the demo finds the projects the old seed made, dated back from the fill, and every fill makes them anew.

use std::collections::BTreeSet;
use std::path::Path;

use ever_pinler_core::id::{IdGenerator as _, SystemIds, WorkspaceId};
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_db::workspaces;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{DataPlan as _, Module as _};
use ever_pinler_test_utils::TEST_NOW;
use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::*;
use crate::ProjectsModule;
use crate::data::ProjectsPlan;

/// What a project of the demo shows: its workspace, name, domain, market, language and when it was made.
type Shown = (String, String, String, String, String, OffsetDateTime);

/// The rows of the recorded case "what the demo workspaces hold after a reset" of `demo/demo.json`, filled at
/// 10:00:01 on the day of the tests.
fn recorded() -> Vec<Shown> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/golden/demo/demo.json");
    let text = std::fs::read_to_string(path).expect("the recording");
    let recording: Value = serde_json::from_str(&text).expect("JSON");
    let steps = recording["steps"].as_array().expect("steps");
    let rows = steps.iter().find_map(|step| step["projects"].as_array());
    let rows = rows.expect("the rows after a reset");
    let shown = |row: &Value| {
        let text = |name: &str| row[name].as_str().expect("a text").to_owned();
        let made = OffsetDateTime::parse(&text("createdAt"), &Rfc3339);
        let made = made.expect("a time");
        let [tenant, name, domain] = ["tenant", "name", "domain"].map(text);
        (tenant, name, domain, text("market"), text("language"), made)
    };
    let mut shown: Vec<Shown> = rows.iter().map(shown).collect();
    shown.sort();
    shown
}

/// Demo workspaces of these names, as the server makes them at start.
async fn demos(txn: &Txn, names: &[&WorkspaceName]) -> Vec<Workspace> {
    let mut made = Vec::new();
    for name in names {
        let workspace = Workspace {
            id: WorkspaceId(SystemIds.next()),
            name: (*name).clone(),
            kind: WorkspaceKind::Demo,
        };
        let added = workspaces::add(txn, &workspace, TEST_NOW).await;
        assert!(added.expect("a workspace"), "a new one");
        made.push(workspace);
    }
    made
}

async fn roles(txn: &Txn) -> Vec<Workspace> {
    let names: Vec<&WorkspaceName> = DEMO_ROLES.iter().map(|role| &role.workspace).collect();
    demos(txn, &names).await
}

/// A host whose clock shows the moment of the recorded fill.
async fn host(database: &TestDatabase) -> TestHost {
    let host = TestHost::new(database.app().await);
    host.clock()
        .advance(Duration::hours(1) + Duration::seconds(1));
    host
}

async fn fill(cx: &ModuleContext, txn: &Txn, workspaces: &[Workspace]) {
    for workspace in workspaces {
        let filled = ProjectsPlan.demo(cx, txn, workspace).await;
        filled.expect("the demo plan");
    }
}

/// Every project with the name of its workspace, sorted as the recording is; each one has its line in the index.
async fn shown(txn: &Txn, workspaces: &[Workspace]) -> Vec<Shown> {
    let projects = project::Entity::find().all(txn.conn()).await;
    let projects = projects.expect("the projects");
    let lines = index::Entity::find().all(txn.conn()).await;
    let lines: BTreeSet<(Uuid, Uuid)> = lines
        .expect("the index")
        .into_iter()
        .map(|line| (line.project_id, line.workspace_id))
        .collect();
    let of_projects = projects.iter().map(|one| (one.id, one.workspace_id));
    assert_eq!(lines, of_projects.collect(), "one line for each project");
    let name_of = |id: Uuid| {
        let workspace = workspaces
            .iter()
            .find(|workspace| workspace.id.uuid() == id);
        workspace
            .expect("a workspace of the test")
            .name
            .as_str()
            .to_owned()
    };
    let shown = |one: project::Model| {
        let workspace = name_of(one.workspace_id);
        let made = one.created_at;
        (
            workspace,
            one.name,
            one.domain,
            one.market,
            one.language,
            made,
        )
    };
    let mut shown: Vec<Shown> = projects.into_iter().map(shown).collect();
    shown.sort();
    shown
}

async fn ids(txn: &Txn) -> BTreeSet<Uuid> {
    let projects = project::Entity::find().all(txn.conn()).await;
    let projects = projects.expect("the projects").into_iter();
    projects.map(|one| one.id).collect()
}

#[tokio::test]
async fn each_role_finds_the_projects_the_old_demo_made() {
    let database = TestDatabase::migrated(ProjectsModule.migrations()).await;
    let host = host(&database).await;
    let cx = host.context(&ProjectsModule);
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let roles = roles(&txn).await;

    fill(&cx, &txn, &roles).await;
    assert_eq!(shown(&txn, &roles).await, recorded());
    txn.commit().await.expect("kept");
}

/// The recorded case "the demo workspace is back as it was, with new ids": an hour later.
#[tokio::test]
async fn a_fill_after_an_erase_makes_the_same_projects_with_new_ids() {
    let database = TestDatabase::migrated(ProjectsModule.migrations()).await;
    let host = host(&database).await;
    let cx = host.context(&ProjectsModule);
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let roles = roles(&txn).await;
    fill(&cx, &txn, &roles).await;
    let before = ids(&txn).await;
    for workspace in &roles {
        let erased = ProjectsPlan.erase(&cx, &txn, workspace.id).await;
        erased.expect("erased");
    }

    host.clock().advance(Duration::hours(1));
    fill(&cx, &txn, &roles).await;
    let after = ids(&txn).await;
    assert_eq!(after.len(), before.len());
    assert!(after.is_disjoint(&before), "new ids");
    let an_hour_later = |row: Shown| {
        let (workspace, name, domain, market, language, made) = row;
        let made = made + Duration::hours(1);
        (workspace, name, domain, market, language, made)
    };
    let expected: Vec<Shown> = recorded().into_iter().map(an_hour_later).collect();
    assert_eq!(shown(&txn, &roles).await, expected);
    txn.commit().await.expect("kept");
}

#[tokio::test]
async fn a_demo_workspace_of_no_role_gets_no_project() {
    let database = TestDatabase::migrated(ProjectsModule.migrations()).await;
    let host = host(&database).await;
    let cx = host.context(&ProjectsModule);
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let other = demos(&txn, &[&WorkspaceName::from_static("demo-of-no-role")]).await;

    fill(&cx, &txn, &other).await;
    assert!(ids(&txn).await.is_empty());
    txn.commit().await.expect("kept");
}
