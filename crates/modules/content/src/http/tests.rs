// SPDX-License-Identifier: Apache-2.0
//! What somebody who calls the operations gets, against the tables and a project service without a database.

mod article_tools;
mod articles;
mod headlines;
mod month;
mod parts;
mod publishing;
mod races;
mod service;
mod settings;
mod site;
mod suggestions;
mod tools;
mod webhooks;
mod writing;

use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use ever_pinler_auth::Grants;
use ever_pinler_core::id::IdGenerator as _;
use ever_pinler_core::principal::{Caller, Principal, Workspace};
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_http::POLICY_EXTENSION;
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_research_data_api::ResearchData;
use ever_pinler_research_data_api::testing::FakeResearchData;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, two_workspaces};
use ever_pinler_usage_api::Usage;
use ever_pinler_usage_api::testing::FakeUsage;
use serde_json::{Value, json};

use crate::ContentModule;

/// The moment the tests stand at, as the API writes it.
const NOW: &str = "2026-03-02T09:00:00.000Z";

/// What the demo answers in place of an operation of the content. The public demo is a flag of the installation, which the
/// guard of the test host does not raise, so the rule is read where the server reads it.
fn demo_refusal(method: &str, path: &str) -> Value {
    let (_, document, _) = crate::http::router().into_parts();
    let document = serde_json::to_value(document).expect("the document");
    let operation = &document["paths"][format!("/v1/projects/{{id}}/content/{path}")][method];
    assert!(operation.is_object(), "{method} {path}");
    operation[POLICY_EXTENSION]["access"]["demo_unavailable"].clone()
}

struct Server {
    database: TestDatabase,
    host: TestHost,
    /// The metered runs of the month.
    usage: FakeUsage,
    projects: Arc<FakeProjects>,
    ids: CountedIds,
}

async fn server() -> Server {
    server_with(None).await
}

/// A server where research is off, or on with these runs.
async fn server_with(research: Option<FakeResearchData>) -> Server {
    server_counting(research, None).await
}

/// The same with the most metered runs of a month, if the operator set it.
async fn server_counting(research: Option<FakeResearchData>, limit: Option<u64>) -> Server {
    let database = TestDatabase::migrated(ContentModule.migrations()).await;
    let projects = Arc::new(FakeProjects::new(Arc::new(FakeIdentity::new())));
    let limits = limit.map_or_else(|| json!({}), |limit| json!({ "*": limit }));
    let month = json!({ "month": "2026-03", "limits": limits });
    let usage = FakeUsage::from_file(&month.to_string()).expect("the made-up month");
    let host = TestHost::new(database.app().await)
        .offer::<dyn Projects>(projects.clone())
        .offer::<dyn Usage>(Arc::new(usage.clone()));
    let host = match research {
        Some(research) => host.offer::<dyn ResearchData>(Arc::new(research)),
        None => host,
    };
    Server {
        database,
        host,
        usage,
        projects,
        ids: CountedIds::default(),
    }
}

impl Server {
    /// A new project of this workspace.
    fn project(&self, workspace: &Workspace) -> ProjectId {
        let id = ProjectId::from(self.ids.next());
        self.projects.add(Project {
            id,
            workspace_id: workspace.id,
            name: "Slotwise".to_owned(),
            domain: "slotwise.example.com".to_owned(),
            market: "US".to_owned(),
            language: "en".to_owned(),
            created_at: TEST_NOW,
        });
        id
    }

    async fn send(
        &self,
        caller: &Principal,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.send_keyed(caller, method, path, body, None).await
    }

    /// Sends a request that carries the key of the click that made it, if there is one. The guard of the server reads it.
    async fn send_keyed(
        &self,
        caller: &Principal,
        method: Method,
        path: &str,
        body: Option<Value>,
        key: Option<&str>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(key) = key {
            request = request.header("idempotency-key", key);
        }
        let request = match body {
            Some(body) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        };
        let request = request.expect("a request");
        let answer = if key.is_some() {
            let grants = Grants::new(Vec::new(), Vec::new());
            let sent = self
                .host
                .send_guarded(&ContentModule, grants, Some(caller), request);
            sent.await
        } else {
            self.host.send(&ContentModule, Some(caller), request).await
        };
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 4_000_000).await;
        let body = body.expect("a body");
        let value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        (status, value)
    }
}

/// A project of the first workspace with its server and the person who runs it.
struct Plan {
    server: Server,
    person: Principal,
    project: ProjectId,
}

async fn plan() -> Plan {
    plan_with(None).await
}

async fn plan_with(research: Option<FakeResearchData>) -> Plan {
    plan_on(server_with(research).await)
}

fn plan_on(server: Server) -> Plan {
    let [acme, _] = two_workspaces();
    let project = server.project(&acme);
    Plan {
        server,
        person: Principal {
            workspace: acme,
            caller: Caller::LocalOwner,
        },
        project,
    }
}

impl Plan {
    /// Calls an operation of the content of the project.
    async fn call(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let path = format!("/v1/projects/{}/content/{path}", self.project.uuid());
        self.server.send(&self.person, method, &path, body).await
    }

    /// Starts something with the key of a click.
    async fn keyed(&self, path: &str, body: Value, key: Option<&str>) -> (StatusCode, Value) {
        let path = format!("/v1/projects/{}/content/{path}", self.project.uuid());
        let server = &self.server;
        let sent = server.send_keyed(&self.person, Method::POST, &path, Some(body), key);
        sent.await
    }

    /// The answer of a call that works.
    async fn done(&self, method: Method, path: &str, body: Option<Value>) -> Value {
        let (status, answer) = self.call(method, path, body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer
    }

    /// The status and the sentence of a refusal.
    async fn refusal(&self, method: Method, path: &str, body: Option<Value>) -> (u16, String) {
        let (status, answer) = self.call(method, path, body).await;
        let sentence = answer["message"].as_str().unwrap_or_default();
        (status.as_u16(), sentence.to_owned())
    }
}
