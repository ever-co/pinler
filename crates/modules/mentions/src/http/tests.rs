// SPDX-License-Identifier: Apache-2.0
//! What somebody who calls the operations gets, against the tables, with the other modules replaced by their fakes.

mod access;
mod approval;
mod beside;
mod bodies;
mod decisions;
mod lengths;
mod outreach;
mod persons;
mod pitches;
mod placements;
mod prospects;
mod recorded;
mod sender;
mod tools;
mod world;
mod writing;

use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use axum::response::Response;
use ever_pinler_core::principal::{Principal, Workspace};
use ever_pinler_db::Db;
use ever_pinler_db::testing::{NamedWorkspaces, TestDatabase};
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_test_utils::{CountedIds, TEST_NOW};
use serde_json::Value;

use crate::MentionsModule;

/// The project numbered `count` in a test.
fn project_id(count: u64) -> ProjectId {
    ProjectId::from(CountedIds::nth(0x9000 + count))
}

fn a_project(workspace: &Workspace, count: u64) -> Project {
    Project {
        id: project_id(count),
        workspace_id: workspace.id,
        name: "Chairbook".to_owned(),
        domain: "chairbook.example.com".to_owned(),
        market: "US".to_owned(),
        language: "en".to_owned(),
        created_at: TEST_NOW,
    }
}

fn projects() -> Arc<FakeProjects> {
    Arc::new(FakeProjects::new(Arc::new(FakeIdentity::new())))
}

/// The module over its tables, with the projects module beside it and no other.
struct Alone {
    host: TestHost,
    projects: Arc<FakeProjects>,
    app: Db,
    /// Fails the test when a statement names no workspace.
    _statements: NamedWorkspaces,
    /// It stays until the test ends.
    _database: TestDatabase,
}

impl Alone {
    /// Another host over the same tables and projects, for a workspace with other modules beside this one.
    fn again(&self) -> TestHost {
        let host = TestHost::new(self.app.clone());
        host.offer::<dyn Projects>(self.projects.clone())
    }
}

async fn alone() -> Alone {
    let database = TestDatabase::migrated(MentionsModule.migrations()).await;
    let projects = projects();
    let (app, statements) = database.app_naming_workspaces().await;
    let host = TestHost::new(app.clone()).offer::<dyn Projects>(projects.clone());
    Alone {
        host,
        projects,
        app,
        _statements: statements,
        _database: database,
    }
}

fn request(method: Method, path: &str, body: Option<String>) -> Request<Body> {
    let request = Request::builder().method(method).uri(path);
    let request = match body {
        Some(body) => request
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body)),
        None => request.body(Body::empty()),
    };
    request.expect("a request")
}

async fn read(answer: Response<Body>) -> (StatusCode, Value) {
    let status = answer.status();
    let body = to_bytes(answer.into_body(), 10_000_000).await;
    let body = body.expect("a body");
    let value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, value)
}

/// Sends a request as this person, without the guard of the server.
async fn send(
    host: &TestHost,
    caller: &Principal,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let request = request(method, path, body.map(|body| body.to_string()));
    read(host.send(&MentionsModule, Some(caller), request).await).await
}
