// SPDX-License-Identifier: Apache-2.0
//! The service of this module on a database, held to the suite every implementation of its contract passes.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_db::testing::{ROLES, Role, TestDatabase};
use ever_pinler_db::{Db, TenantTxn, workspaces};
use ever_pinler_identity_api::Visitors;
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_mod_projects::ProjectsModule;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_projects_api::testing::conformance::{self, Bench};
use ever_pinler_projects_api::testing::new_project;
use ever_pinler_projects_api::{Hold, HoldProject, ProjectId, Projects};
use ever_pinler_test_utils::{TEST_NOW, Transactions, call_in, operator_of, two_workspaces};
use serde_json::json;
use tokio::time::timeout;

struct ModuleBench {
    _database: TestDatabase,
    host: TestHost,
    db: Db,
    identity: FakeIdentity,
    projects: Arc<dyn Projects>,
}

impl ModuleBench {
    async fn new(role: Role) -> Self {
        let database = TestDatabase::migrated(ProjectsModule.migrations()).await;
        let db = database.app_as(role).await;
        let identity = FakeIdentity::new();
        let host = TestHost::new(db.clone()).offer::<dyn Visitors>(Arc::new(identity.clone()));
        Self {
            _database: database,
            projects: host.service::<dyn Projects>(&ProjectsModule),
            host,
            db,
            identity,
        }
    }
}

#[async_trait]
impl Transactions for ModuleBench {
    type Transaction = TenantTxn;

    async fn begin(&self, workspace: WorkspaceId) -> TenantTxn {
        self.db.begin(workspace).await
    }

    async fn keep(&self, transaction: TenantTxn) {
        self.db.keep(transaction).await;
    }

    async fn undo(&self, transaction: TenantTxn) {
        self.db.undo(transaction).await;
    }
}

#[async_trait]
impl Bench for ModuleBench {
    fn projects(&self) -> Arc<dyn Projects> {
        self.projects.clone()
    }

    fn identity(&self) -> &FakeIdentity {
        &self.identity
    }

    async fn add_workspace(&self, workspace: &Workspace) {
        let txn = self.db.plain_txn().await.expect("a transaction");
        let added = workspaces::add(&txn, workspace, TEST_NOW).await;
        added.expect("an answer");
        txn.commit().await.expect("what was done is kept");
    }

    async fn choose_time_zone(&self, workspace: &Workspace, id: ProjectId, name: Option<&str>) {
        let input = json!({ "timeZone": name });
        let request = Request::put(format!("/v1/projects/{id}/time-zone"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(input.to_string()));
        let request = request.expect("a request");
        let caller = operator_of(workspace);
        let answer = self.host.send(&ProjectsModule, Some(&caller), request);
        assert_eq!(answer.await.status(), StatusCode::OK);
    }
}

#[tokio::test]
async fn projects_stay_in_their_workspace() {
    for role in ROLES {
        conformance::reading(&ModuleBench::new(role).await).await;
    }
}

#[tokio::test]
async fn the_newest_project_comes_first() {
    for role in ROLES {
        conformance::listing(&ModuleBench::new(role).await).await;
    }
}

#[tokio::test]
async fn a_project_is_made_by_its_rules() {
    for role in ROLES {
        conformance::creating(&ModuleBench::new(role).await).await;
    }
}

#[tokio::test]
async fn a_project_is_held_for_its_own_workspace_only() {
    for role in ROLES {
        conformance::holding(&ModuleBench::new(role).await).await;
    }
}

#[tokio::test]
async fn a_project_goes_by_utc_until_somebody_chooses() {
    for role in ROLES {
        conformance::time_zones(&ModuleBench::new(role).await).await;
    }
}

#[tokio::test]
async fn who_holds_a_project_makes_the_next_one_wait() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, birch] = two_workspaces();
    let call = call_in(&acme);
    let made = bench.projects.create(&call, new_project(1)).await;
    let project = made.expect("an answer").expect("a project");
    let alone = HoldProject {
        id: project.id,
        hold: Hold::Alone,
    };

    let first = bench.begin(acme.id).await;
    let held = bench.projects.hold(&call, &first, alone).await;
    held.expect("an answer").expect("the project");
    let second = bench.begin(acme.id).await;
    let waiting = bench.projects.hold(&call, &second, alone);
    tokio::pin!(waiting);
    let too_early = timeout(Duration::from_millis(300), &mut waiting).await;
    too_early.expect_err("it waits for the first");
    bench.keep(first).await;
    let held = waiting.await.expect("an answer");
    assert_eq!(held, Ok(project));

    let refused = bench.projects.hold(&call_in(&birch), &second, alone).await;
    assert_eq!(refused.expect_err("refused").code, "other_workspace");
}

#[tokio::test]
async fn who_holds_a_project_with_others_waits_for_none_of_them() {
    let bench = ModuleBench::new(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let call = call_in(&acme);
    let made = bench.projects.create(&call, new_project(1)).await;
    let project = made.expect("an answer").expect("a project");
    let asked = |hold| HoldProject {
        id: project.id,
        hold,
    };
    let at_once = Duration::from_secs(5);

    let first = bench.begin(acme.id).await;
    let second = bench.begin(acme.id).await;
    for open in [&first, &second] {
        let held = bench.projects.hold(&call, open, asked(Hold::Shared));
        let held = timeout(at_once, held).await.expect("no wait");
        assert_eq!(held.expect("an answer"), Ok(project.clone()));
    }

    let third = bench.begin(acme.id).await;
    let alone = bench.projects.hold(&call, &third, asked(Hold::Alone));
    tokio::pin!(alone);
    let too_early = timeout(Duration::from_millis(300), &mut alone).await;
    too_early.expect_err("alone waits for both");
    bench.keep(first).await;
    let still = timeout(Duration::from_millis(300), &mut alone).await;
    still.expect_err("and for the second one too");
    bench.keep(second).await;
    let held = alone.await.expect("an answer");
    assert_eq!(held, Ok(project));
}
