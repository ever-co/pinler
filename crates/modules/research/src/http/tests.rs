// SPDX-License-Identifier: Apache-2.0
//! What somebody who calls the operations gets, and what the job of a run does, against the tables, a made-up supplier
//! that answers from a file, a project service without a database and the made-up months of usage. Each test names the
//! old check it keeps.

mod actions;
mod elsewhere;
mod packs;
pub(crate) mod parts;
mod plans;
mod rules;
mod supplier;

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use ever_pinler_auth::Grants;
use ever_pinler_core::id::KeyId;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::{Caller, Principal, Workspace, WorkspaceKind};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{NamedWorkspaces, TestDatabase};
use ever_pinler_db::workspaces;
use ever_pinler_identity_api::Visitors;
use ever_pinler_identity_api::testing::{FakeIdentity, visitor};
use ever_pinler_jobs::{Job, JobEnd, JobError};
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Module as _, OfferedTool, tools_of};
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_research_provider_api::ResearchProvider;
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use ever_pinler_usage_api::testing::FakeUsage;
use ever_pinler_usage_api::{LIMIT_REACHED, Usage};
use ever_pinler_workspaces_api::KeyScope;
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::ResearchModule;
use crate::collect::{FAILED, INTERRUPTED, UNAVAILABLE};
use crate::series::series_of;
use crate::tables::action;
use parts::OneSupplier;
use supplier::{MadeUpSerp, NO_ANSWER, SILENT};

const PROJECT: Uuid = Uuid::from_u128(0x0195_5000_0000_7000_8000_0000_0000_c0fe);
const ELSEWHERE: Uuid = Uuid::from_u128(0x0195_5000_0000_7000_8000_0000_0000_beef);
const RUNS: &str = "/v1/projects/01955000-0000-7000-8000-00000000c0fe/runs";
/// The project of a visitor.
const VISITED: Uuid = Uuid::from_u128(0x0195_5000_0000_7000_8000_0000_0000_f00d);

struct Server {
    _database: TestDatabase,
    _statements: NamedWorkspaces,
    host: TestHost,
    supplier: Arc<OneSupplier>,
    projects: FakeProjects,
    usage: FakeUsage,
    owner: Principal,
}

fn project(id: Uuid, workspace: &Workspace) -> Project {
    Project {
        id: ProjectId(id),
        workspace_id: workspace.id,
        name: "Harbor Cafe".to_owned(),
        domain: "harbor-cafe.example.com".to_owned(),
        market: "US".to_owned(),
        language: "en".to_owned(),
        created_at: TEST_NOW,
    }
}

/// A project of the first workspace, one of the second, one of a visitor, the made-up supplier and the made-up
/// months: the first workspace has 3 units left.
async fn server() -> Server {
    server_with(Vec::new()).await
}

/// The same with these projects beside them.
async fn server_with(more: Vec<Project>) -> Server {
    let database = TestDatabase::migrated(ResearchModule.migrations()).await;
    let txn = database
        .app()
        .await
        .plain_txn()
        .await
        .expect("a transaction");
    let added = workspaces::add(&txn, &visitor(1).own_workspace, TEST_NOW).await;
    assert!(added.expect("an answer"), "the workspace of the visitor");
    txn.commit().await.expect("the workspace is kept");
    let [acme, other] = two_workspaces();
    let identity = FakeIdentity::new();
    identity.add_person(visitor(1));
    let projects = FakeProjects::new(Arc::new(identity.clone()));
    projects.add(project(PROJECT, &acme));
    projects.add(project(ELSEWHERE, &other));
    projects.add(project(VISITED, &visitor(1).own_workspace));
    for one in more {
        projects.add(one);
    }
    let supplier = Arc::new(OneSupplier::new());
    let usage = FakeUsage::sample().expect("the made-up months");
    let (app, statements) = database.app_naming_workspaces().await;
    let host = TestHost::new(app)
        .offer::<dyn Projects>(Arc::new(projects.clone()))
        .offer::<dyn ResearchProvider>(Arc::new(MadeUpSerp))
        .offer::<dyn Usage>(Arc::new(usage.clone()))
        .offer::<dyn Visitors>(Arc::new(identity))
        .parts(supplier.clone());
    Server {
        _database: database,
        _statements: statements,
        host,
        supplier,
        projects,
        usage,
        owner: operator_of(&acme),
    }
}

fn request(method: Method, path: &str, body: Option<&Value>, key: Option<&str>) -> Request<Body> {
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
    request.expect("a request")
}

async fn answer_of(answer: axum::http::Response<Body>) -> (StatusCode, Value) {
    let status = answer.status();
    let body = to_bytes(answer.into_body(), 1_000_000)
        .await
        .expect("a body");
    let value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body).expect("json")
    };
    (status, value)
}

fn measure(samples: u64, term: &str) -> Value {
    json!({ "providerId": "made-up-serp", "capability": "measure", "input": { "samples": samples, "term": term } })
}

fn key_of(workspace: &Workspace, scope: KeyScope) -> Principal {
    Principal {
        caller: Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(7)),
            scopes: BTreeSet::from([scope.name()]),
        },
        ..operator_of(workspace)
    }
}

impl Server {
    async fn send(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let sent = request(method, path, body.as_ref(), None);
        let answer = self.host.send(&ResearchModule, Some(&self.owner), sent);
        answer_of(answer.await).await
    }

    /// Sends through the guard of the server, which reads the request key.
    async fn send_keyed(&self, body: Value, key: &str) -> (StatusCode, Value) {
        let sent = request(Method::POST, RUNS, Some(&body), Some(key));
        self.through_guard(&self.owner, sent).await
    }

    async fn guarded(
        &self,
        caller: &Principal,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let sent = request(method, path, body.as_ref(), None);
        self.through_guard(caller, sent).await
    }

    async fn through_guard(&self, caller: &Principal, sent: Request<Body>) -> (StatusCode, Value) {
        let grants = Grants::new(KeyScope::declared(), Vec::new());
        let answer = self
            .host
            .send_guarded(&ResearchModule, grants, Some(caller), sent);
        answer_of(answer.await).await
    }

    /// Starts a run and answers it.
    async fn start(&self, body: Value) -> Value {
        let (status, run) = self.send(Method::POST, RUNS, Some(body)).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{run}");
        run
    }

    /// The queued job of a run.
    fn job_of(&self, run: &Value) -> Job {
        let id = run["id"].as_str().and_then(|id| Uuid::parse_str(id).ok());
        let jobs = self.host.jobs().into_iter();
        let mut of_run = jobs.filter(|job| job.record == id);
        of_run.next().expect("the job of the run")
    }

    /// Runs the job of a run once.
    async fn collect(&self, run: &Value) -> Result<(), JobError> {
        let cx = self.host.context(&ResearchModule);
        let declared = ResearchModule.jobs();
        declared[0].handler.run(&cx, &self.job_of(run)).await
    }

    async fn end(&self, run: &Value, end: JobEnd) {
        let cx = self.host.context(&ResearchModule);
        let declared = ResearchModule.jobs();
        let ended = declared[0]
            .handler
            .ended(&cx, &self.job_of(run), &end)
            .await;
        ended.expect("the run ends");
    }

    async fn read(&self, run: &Value) -> Value {
        let id = run["id"].as_str().unwrap_or_default();
        let (status, read) = self.send(Method::GET, &format!("{RUNS}/{id}"), None).await;
        assert_eq!(status, StatusCode::OK, "{read}");
        read
    }

    /// The ends the module said, as (status, capability).
    fn finished(&self) -> Vec<(String, String)> {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let events = self.host.events().into_iter();
        let ours = events.filter(|event| event.event_type.as_str() == "research.run.finished.v1");
        let said = ours.map(|event| (text(&event.data["status"]), text(&event.data["capability"])));
        said.collect()
    }

    /// The actions of the first workspace, as (priority, title), in the order of their recommendations.
    async fn actions(&self) -> Vec<(String, String)> {
        let scope = TenantScope::for_workspace(two_workspaces()[0].id);
        let cx = self.host.context(&ResearchModule);
        let txn = cx.txn(&scope).await.expect("a transaction");
        let rows = action::Entity::find()
            .filter(action::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
            .order_by_asc(action::Column::Ordinal)
            .all(txn.conn())
            .await
            .expect("the actions");
        rows.into_iter()
            .map(|row| (row.priority, row.title))
            .collect()
    }
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

#[tokio::test]
async fn a_run_is_queued_with_its_series_and_one_job_and_reads_back_in_the_old_shape() {
    let server = server().await;
    let run = server.start(measure(2, "espresso beans")).await;
    assert_eq!(run["status"], "queued");
    assert_eq!(run["projectId"], PROJECT.to_string());
    assert_eq!(run["providerId"], "made-up-serp");
    assert_eq!(
        run["input"],
        json!({ "samples": 2, "term": "espresso beans" })
    );
    let [acme, _] = two_workspaces();
    let input = object(json!({ "samples": 2, "term": "espresso beans" }));
    let series = series_of(
        &project(PROJECT, &acme),
        "made-up-serp",
        "measure",
        &input,
        &[],
    );
    assert_eq!(run["series"], series);
    let members: BTreeSet<&str> = run
        .as_object()
        .expect("a run")
        .keys()
        .map(String::as_str)
        .collect();
    let old = BTreeSet::from([
        "id",
        "projectId",
        "scheduleId",
        "providerId",
        "capability",
        "input",
        "series",
        "status",
        "error",
        "observations",
        "recommendations",
        "cost",
        "createdAt",
        "startedAt",
        "completedAt",
    ]);
    assert_eq!(
        members, old,
        "every member of the old run, the request key left out"
    );
    assert_eq!(server.host.jobs().len(), 1);
    assert_eq!(server.read(&run).await, run);
}

#[tokio::test]
async fn a_repeated_key_answers_the_run_and_another_request_with_the_key_is_refused() {
    let server = server().await;
    let sent = |body| server.send_keyed(body, "weekly:espresso");
    let (status, first) = sent(measure(2, "espresso beans")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{first}");
    let (status, again) = sent(json!({ "providerId": "made-up-serp", "capability": "measure", "input": { "term": "espresso beans", "samples": 2 } })).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{again}");
    assert_eq!(
        again["id"], first["id"],
        "the same input in another order is the same request"
    );
    assert_eq!(server.host.jobs().len(), 1, "a repeat queues nothing");
    let (status, refused) = sent(measure(3, "espresso beans")).await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert_eq!(
        refused["message"],
        "This idempotency key belongs to another request."
    );
    let (status, without) = server
        .send(Method::POST, RUNS, Some(measure(2, "espresso beans")))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{without}");
    assert_ne!(
        without["id"], first["id"],
        "without a key a repeat is a second run"
    );
}

#[tokio::test]
async fn a_run_is_refused_with_the_sentences_of_the_old_app_in_its_order() {
    let server = server().await;
    let refused = |body: Value| server.send(Method::POST, RUNS, Some(body));
    let other = json!({ "providerId": "made-up-news", "capability": "measure", "input": {} });
    let (status, answer) = refused(other).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (
            StatusCode::BAD_REQUEST,
            Some("The selected provider does not support this capability.")
        )
    );
    let unknown =
        json!({ "providerId": "made-up-serp", "capability": "no-such-offer", "input": {} });
    let (status, answer) = refused(unknown).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (
            StatusCode::BAD_REQUEST,
            Some("The selected provider does not support this capability.")
        )
    );
    let (status, answer) = refused(measure(9, "espresso beans")).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (StatusCode::BAD_REQUEST, Some("Enter one to five samples."))
    );
    let (status, answer) = refused(measure(2, " ")).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (
            StatusCode::BAD_REQUEST,
            Some("Research term must be filled in.")
        )
    );
    let not_an_address = json!({ "providerId": "made-up-serp", "capability": "read-page", "input": { "url": "harbor-cafe" } });
    let (status, answer) = refused(not_an_address).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (StatusCode::BAD_REQUEST, Some("Invalid operation inputs.")),
        "a refusal of the supplier without a sentence for a person"
    );
    server.supplier.configure(false);
    let (status, answer) = refused(measure(2, "espresso beans")).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Some("This research provider requires configuration.")
        )
    );
    server.supplier.switch(false);
    let (status, answer) = refused(measure(2, "espresso beans")).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Some("This research provider is disabled.")
        )
    );
    let bad = json!({ "providerId": "Made Up", "capability": "measure", "input": {} });
    let (status, _) = refused(bad).await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "the old limits of a supplier id"
    );
    assert!(server.host.jobs().is_empty(), "a refused run is not stored");
}

#[tokio::test]
async fn a_key_that_only_reads_lists_runs_and_cannot_start_one() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let reader = key_of(&acme, KeyScope::Read);
    let (status, _) = server
        .guarded(
            &reader,
            Method::POST,
            RUNS,
            Some(measure(2, "espresso beans")),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, listed) = server.guarded(&reader, Method::GET, RUNS, None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let researcher = key_of(&acme, KeyScope::Research);
    let (status, run) = server
        .guarded(
            &researcher,
            Method::POST,
            RUNS,
            Some(measure(2, "espresso beans")),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{run}");
}

#[tokio::test]
async fn runs_are_listed_newest_first_by_page_and_by_series() {
    let server = server().await;
    let first = server.start(measure(2, "espresso beans")).await;
    server.host.clock().advance(time::Duration::minutes(1));
    let second = server.start(measure(2, "oat milk")).await;
    let (status, listed) = server.send(Method::GET, RUNS, None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed[0]["id"], second["id"]);
    assert_eq!(listed[1]["id"], first["id"]);
    let (_, page) = server
        .send(Method::GET, &format!("{RUNS}?limit=1&offset=1"), None)
        .await;
    assert_eq!(page.as_array().map(Vec::len), Some(1));
    assert_eq!(page[0]["id"], first["id"]);
    let series = first["series"].as_str().unwrap_or_default();
    let (_, of_series) = server
        .send(Method::GET, &format!("{RUNS}?series={series}"), None)
        .await;
    assert_eq!(of_series.as_array().map(Vec::len), Some(1));
    let (status, wrong) = server
        .send(Method::GET, &format!("{RUNS}?series=ABC"), None)
        .await;
    assert_eq!(
        (status, wrong["message"].as_str()),
        (StatusCode::BAD_REQUEST, Some("Invalid series."))
    );
    let (status, wrong) = server
        .send(Method::GET, &format!("{RUNS}?limit=0"), None)
        .await;
    assert_eq!(
        (status, wrong["message"].as_str()),
        (
            StatusCode::BAD_REQUEST,
            Some("Page parameter outside supported range.")
        )
    );
    let (status, wrong) = server
        .send(Method::GET, &format!("{RUNS}?offset=first"), None)
        .await;
    assert_eq!(
        (status, wrong["message"].as_str()),
        (StatusCode::BAD_REQUEST, Some("Invalid page parameter."))
    );
}

#[tokio::test]
async fn runs_are_filtered_by_state_and_supplier_over_every_run_of_the_project() {
    let server = server().await;
    let done = server.start(measure(2, "espresso beans")).await;
    server.collect(&done).await.expect("the run is collected");
    server.host.clock().advance(time::Duration::minutes(1));
    let waiting = server.start(measure(2, "oat milk")).await;
    let server = &server;
    let listed = |query: &str| {
        let path = format!("{RUNS}?{query}");
        async move { server.send(Method::GET, &path, None).await }
    };
    let ids = |page: &Value| -> Vec<Value> {
        page.as_array().map_or_else(Vec::new, |runs| {
            runs.iter().map(|run| run["id"].clone()).collect()
        })
    };
    let (status, completed) = listed("status=completed").await;
    assert_eq!(status, StatusCode::OK, "{completed}");
    assert_eq!(ids(&completed), vec![done["id"].clone()]);
    let (_, queued) = listed("status=queued&provider=made-up-serp").await;
    assert_eq!(ids(&queued), vec![waiting["id"].clone()]);
    let (_, second) = listed("provider=made-up-serp&limit=1&offset=1").await;
    assert_eq!(ids(&second), vec![done["id"].clone()]);
    let (_, other) = listed("provider=made-up-news").await;
    assert_eq!(ids(&other), Vec::<Value>::new());
    for wrong in ["status=lost", "provider=Made%20up", "provider="] {
        let (status, refused) = listed(wrong).await;
        assert_eq!(
            (status, refused["message"].as_str()),
            (StatusCode::BAD_REQUEST, Some("Invalid run filter.")),
            "{wrong}"
        );
    }
}

#[tokio::test]
async fn a_run_or_project_of_another_workspace_is_not_found() {
    let server = server().await;
    let missing = format!("{RUNS}/{}", Uuid::from_u128(1));
    let (status, answer) = server.send(Method::GET, &missing, None).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (StatusCode::NOT_FOUND, Some("Run was not found."))
    );
    let elsewhere = format!("/v1/projects/{ELSEWHERE}/runs");
    let (status, answer) = server.send(Method::GET, &elsewhere, None).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (StatusCode::NOT_FOUND, Some("Project was not found."))
    );
}

#[tokio::test]
async fn the_job_asks_the_supplier_once_and_keeps_its_findings_with_an_action_for_each_recommendation()
 {
    let server = server().await;
    let run = server.start(measure(2, "espresso beans")).await;
    server.collect(&run).await.expect("the run completes");
    let read = server.read(&run).await;
    assert_eq!(read["status"], "completed");
    assert_eq!(read["error"], Value::Null);
    assert_eq!(
        read["observations"][0],
        json!({ "kind": "local-measurement", "label": "espresso beans", "value": 2 })
    );
    assert_eq!(
        read["observations"][1]["details"],
        json!({ "state": "found" })
    );
    assert_eq!(read["recommendations"][0]["priority"], "high");
    assert_eq!(read["recommendations"][1].get("priority"), None);
    assert_eq!(read["cost"], json!({ "amount": 0.012, "currency": "USD" }));
    assert!(read["startedAt"].is_string() && read["completedAt"].is_string());
    let reserved = server
        .usage
        .asked()
        .into_iter()
        .filter(|asked| asked.starts_with("reserve"));
    assert_eq!(
        reserved.count(),
        1,
        "the two calls are reserved before the supplier is asked"
    );
    assert_eq!(
        server.finished(),
        vec![("completed".to_owned(), "measure".to_owned())]
    );
    let actions = server.actions().await;
    assert_eq!(
        actions,
        vec![
            ("high".to_owned(), "Add the opening hours".to_owned()),
            ("medium".to_owned(), "Name the roast".to_owned())
        ]
    );
    server
        .collect(&run)
        .await
        .expect("a second attempt does nothing");
    assert_eq!(server.finished().len(), 1);
}

#[tokio::test]
async fn a_run_past_the_units_of_the_month_fails_before_any_call() {
    let server = server().await;
    let run = server.start(measure(5, "espresso beans")).await;
    server.collect(&run).await.expect("the run ends");
    let read = server.read(&run).await;
    assert_eq!(read["status"], "failed");
    assert_eq!(read["error"], LIMIT_REACHED);
    assert_eq!(
        read["startedAt"],
        Value::Null,
        "the supplier was never asked"
    );
    assert_eq!(
        server.finished(),
        vec![("failed".to_owned(), "measure".to_owned())]
    );
}

#[tokio::test]
async fn a_supplier_switched_off_after_the_start_fails_the_run_without_a_call() {
    let server = server().await;
    let run = server.start(measure(2, "espresso beans")).await;
    server.supplier.switch(false);
    server.collect(&run).await.expect("the run ends");
    let read = server.read(&run).await;
    assert_eq!(
        (read["status"].as_str(), read["error"].as_str()),
        (Some("failed"), Some(UNAVAILABLE))
    );
}

#[tokio::test]
async fn a_failing_supplier_leaves_the_general_sentence_and_its_own_words_in_the_log() {
    let server = server().await;
    let page = json!({ "providerId": "made-up-serp", "capability": "read-page", "input": { "url": "https://broken.example.com/" } });
    let run = server.start(page).await;
    let failed = server.collect(&run).await;
    assert!(matches!(failed, Err(JobError::Permanent(_))), "{failed:?}");
    let read = server.read(&run).await;
    assert_eq!(
        (read["status"].as_str(), read["error"].as_str()),
        (Some("failed"), Some(FAILED))
    );
    assert!(
        !read.to_string().contains("made-up-secret"),
        "the supplier's words stay in the log"
    );
    let read_free = json!({ "providerId": "made-up-serp", "capability": "read-page", "input": { "url": "https://harbor-cafe.example.com/" } });
    let free = server.start(read_free).await;
    server.collect(&free).await.expect("a free run completes");
    let reserved = server
        .usage
        .asked()
        .into_iter()
        .filter(|asked| asked.starts_with("reserve"));
    assert_eq!(reserved.count(), 0, "a free run reserves nothing");
}

#[tokio::test]
async fn a_free_supplier_without_an_account_tells_why_its_run_failed() {
    let server = server().await;
    let page = json!({ "providerId": "made-up-serp", "capability": "read-page", "input": { "url": SILENT } });
    let run = server.start(page).await;
    let failed = server.collect(&run).await;
    assert!(matches!(failed, Err(JobError::Permanent(_))), "{failed:?}");
    let read = server.read(&run).await;
    assert_eq!(
        (read["status"].as_str(), read["error"].as_str()),
        (Some("failed"), Some(NO_ANSWER))
    );
    assert!(!read.to_string().contains("made-up-secret"));
}

#[tokio::test]
async fn a_run_past_its_hour_is_failed_as_interrupted_once() {
    let server = server().await;
    let run = server.start(measure(2, "espresso beans")).await;
    server.end(&run, JobEnd::PastLimit).await;
    server
        .end(
            &run,
            JobEnd::Failed {
                log: "again".to_owned(),
            },
        )
        .await;
    let read = server.read(&run).await;
    assert_eq!(
        (read["status"].as_str(), read["error"].as_str()),
        (Some("failed"), Some(INTERRUPTED))
    );
    assert_eq!(server.finished().len(), 1, "an ended run ends once");
}

/// The old check: the comparison in `tenant-scoped HTTP research, replay, briefs, recurring checks and restart`.
#[tokio::test]
async fn two_completed_runs_of_one_series_stand_side_by_side() {
    let server = server().await;
    let baseline = server.start(measure(1, "harbor cafe")).await;
    let current = server.start(measure(1, "harbor cafe")).await;
    let other = server.start(measure(1, "pier kitchen")).await;
    let id = |run: &Value| run["id"].as_str().unwrap_or_default().to_owned();
    let compare = |run: &Value, with: &str| format!("{RUNS}/{}/compare/{with}", id(run));
    let refused = |answer: (StatusCode, Value)| (answer.0, answer.1["message"].clone());

    let waiting = server
        .send(Method::GET, &compare(&current, &id(&baseline)), None)
        .await;
    let not_comparable = json!("Comparisons require completed measurements of the same series.");
    assert_eq!(
        refused(waiting),
        (StatusCode::CONFLICT, not_comparable.clone())
    );
    for run in [&baseline, &current, &other] {
        server.collect(run).await.expect("the run is collected");
    }

    let (status, found) = server
        .send(Method::GET, &compare(&current, &id(&baseline)), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(found["series"], current["series"]);
    assert_eq!(found["current"], server.read(&current).await);
    assert_eq!(found["baseline"], server.read(&baseline).await);

    let itself = server
        .send(Method::GET, &compare(&current, &id(&current)), None)
        .await;
    let choose_two = json!("Choose two different completed runs.");
    assert_eq!(refused(itself), (StatusCode::BAD_REQUEST, choose_two));
    let stranger = server
        .send(Method::GET, &compare(&current, &id(&other)), None)
        .await;
    assert_eq!(refused(stranger), (StatusCode::CONFLICT, not_comparable));
    let missing = Uuid::from_u128(1).to_string();
    let nothing = server
        .send(Method::GET, &compare(&current, &missing), None)
        .await;
    let not_found = json!("Run was not found.");
    assert_eq!(refused(nothing), (StatusCode::NOT_FOUND, not_found));
}

#[tokio::test]
async fn a_brief_needs_a_completed_run_and_a_run_has_one_brief() {
    let server = server().await;
    let briefs = format!("/v1/projects/{PROJECT}/briefs");
    let run = server.start(measure(2, "espresso beans")).await;
    let asked = json!({ "runId": run["id"] });
    let (status, refused) = server
        .send(Method::POST, &briefs, Some(asked.clone()))
        .await;
    assert_eq!(
        (status, refused["message"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("A completed research run is required.")
        )
    );
    server.collect(&run).await.expect("the run completes");
    let (status, brief) = server
        .send(Method::POST, &briefs, Some(asked.clone()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{brief}");
    assert_eq!(brief["title"], "Harbor Cafe · measure research brief");
    assert_eq!(brief["recommendations"].as_array().map(Vec::len), Some(2));
    assert_eq!(brief["observations"].as_array().map(Vec::len), Some(2));
    let (_, again) = server.send(Method::POST, &briefs, Some(asked)).await;
    assert_eq!(again["id"], brief["id"]);
    let (status, listed) = server.send(Method::GET, &briefs, None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed, json!([brief]));
    let missing = json!({ "runId": Uuid::from_u128(1) });
    let (status, answer) = server.send(Method::POST, &briefs, Some(missing)).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (StatusCode::NOT_FOUND, Some("Run was not found."))
    );
}

#[tokio::test]
async fn an_estimate_keeps_the_plan_and_what_the_series_cost_and_calls_no_supplier() {
    let server = server().await;
    let estimates = format!("/v1/projects/{PROJECT}/estimates");
    let run = server.start(measure(2, "espresso beans")).await;
    server.collect(&run).await.expect("the run completes");
    let (status, estimate) = server
        .send(Method::POST, &estimates, Some(measure(2, "espresso beans")))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{estimate}");
    assert_eq!(estimate["series"], run["series"]);
    assert_eq!(estimate["meteredRuns"], 1);
    assert_eq!(estimate["plannedCalls"], 2);
    let cost = json!({ "currency": "USD", "samples": 1, "minimum": 0.012, "maximum": 0.012, "mean": 0.012 });
    assert_eq!(estimate["cost"], cost);
    let (_, fresh) = server
        .send(Method::POST, &estimates, Some(measure(3, "oat milk")))
        .await;
    assert_eq!(
        fresh["cost"],
        Value::Null,
        "a series without a run has no cost"
    );
    let unknown =
        json!({ "providerId": "made-up-serp", "capability": "no-such-offer", "input": {} });
    let (status, answer) = server.send(Method::POST, &estimates, Some(unknown)).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (StatusCode::BAD_REQUEST, Some("Unknown research operation."))
    );
    server.supplier.switch(false);
    let (status, _) = server
        .send(Method::POST, &estimates, Some(measure(1, "espresso beans")))
        .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "an estimate of a supplier that is off is still made"
    );
    let (_, listed) = server.send(Method::GET, &estimates, None).await;
    assert_eq!(listed.as_array().map(Vec::len), Some(3));
    assert_eq!(listed[2]["id"], estimate["id"], "the newest first");
}

#[tokio::test]
async fn the_price_of_a_run_says_what_it_uses_and_stores_nothing() {
    let server = server().await;
    let price = format!("{RUNS}/price");
    let (status, priced) = server
        .send(Method::POST, &price, Some(measure(3, "espresso beans")))
        .await;
    assert_eq!(status, StatusCode::OK, "{priced}");
    assert_eq!(
        priced["most"],
        json!([{ "amount": 3, "unit": "supplier calls" }])
    );
    assert_eq!(
        priced["mostUsd"],
        Value::Null,
        "nobody checked the price of the made-up supplier"
    );
    assert_eq!(priced["meteredRuns"], 1);
    let free = json!({ "providerId": "made-up-serp", "capability": "read-page", "input": { "url": "https://harbor-cafe.example.com/" } });
    let (_, priced) = server.send(Method::POST, &price, Some(free)).await;
    assert_eq!(priced["most"], json!([]));
    let (status, _) = server
        .send(Method::POST, &price, Some(measure(9, "espresso beans")))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, listed) = server.send(Method::GET, RUNS, None).await;
    assert_eq!(listed, json!([]));
    assert_eq!(server.host.jobs().len(), 0);
}

#[test]
fn starting_a_run_asks_a_person_first_with_the_price_its_pricer_reads() {
    let (tools, problems) = tools_of(&ResearchModule);
    assert_eq!(problems, Vec::<String>::new());
    let named = |name: &str| {
        tools
            .iter()
            .find(|tool| tool.note.name.as_str() == name)
            .expect(name)
    };
    let run = named("run_research");
    let pricer = run.note.priced_by.as_ref().map(ToolName::as_str);
    assert_eq!(pricer, Some("price_research"));
    assert_eq!(named("price_research").hints.read_only, Some(true));
    let offered = OfferedTool {
        name: "run_research".to_owned(),
        module: ResearchModule.id(),
        description: run.description.clone(),
        input: run.input.clone(),
        hints: run.hints,
        priced_by: pricer.map(str::to_owned),
        decision: None,
        change: None,
        outside_text: true,
    };
    assert!(offered.asks_first());
    let reads = [
        "list_runs",
        "get_run",
        "list_briefs",
        "list_estimates",
        "price_research",
    ];
    for name in reads {
        assert_eq!(named(name).hints.read_only, Some(true), "{name}");
    }
}

#[tokio::test]
async fn a_visitor_starts_ten_runs_and_reads_why_there_is_no_eleventh() {
    let server = server().await;
    let guest = operator_of(&visitor(1).own_workspace);
    let runs = format!("/v1/projects/{VISITED}/runs");
    let start = |body| server.guarded(&guest, Method::POST, &runs, Some(body));
    let (status, refused) = start(json!({ "providerId": "made-up-serp", "capability": "read-page", "input": { "url": "https://harbor-cafe.example.com/", "maxPages": 11 } })).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["message"], "Sign up to audit more than 10 pages.");
    for count in 1..=10 {
        let (status, run) = start(measure(1, &format!("espresso {count}"))).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{run}");
    }
    let (status, refused) = start(measure(1, "espresso 11")).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["code"], "ACCOUNT_REQUIRED");
    assert_eq!(
        refused["message"],
        "Sign up to start more than 10 research runs."
    );
    let (_, listed) = server.guarded(&guest, Method::GET, &runs, None).await;
    assert_eq!(
        listed.as_array().map(Vec::len),
        Some(10),
        "a refused run is not kept"
    );
}

#[tokio::test]
async fn the_demo_runs_no_live_research_and_still_reads_a_price() {
    let server = server().await;
    let [_, mut demo] = two_workspaces();
    demo.kind = WorkspaceKind::Demo;
    let caller = operator_of(&demo);
    let runs = format!("/v1/projects/{ELSEWHERE}/runs");
    let (status, refused) = server
        .guarded(
            &caller,
            Method::POST,
            &runs,
            Some(measure(2, "espresso beans")),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["code"], "DEMO_UNAVAILABLE");
    assert_eq!(
        refused["message"],
        "The demo runs no live research. Import a captured answer or a saved page, or open your own workspace to collect live results."
    );
    let other = json!({ "providerId": "made-up-serp", "capability": "no-such-offer", "input": {} });
    let (status, refused) = server
        .guarded(&caller, Method::POST, &runs, Some(other))
        .await;
    assert_eq!(
        (status, refused["message"].as_str()),
        (
            StatusCode::BAD_REQUEST,
            Some("The selected provider does not support this capability.")
        ),
        "an offer it lacks comes first"
    );
    let price = format!("{runs}/price");
    let (status, priced) = server
        .guarded(
            &caller,
            Method::POST,
            &price,
            Some(measure(2, "espresso beans")),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{priced}");
    assert_eq!(server.host.jobs().len(), 0);
}
