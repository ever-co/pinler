// SPDX-License-Identifier: Apache-2.0
//! Runs of tools: at once or in the background, with their result, a miss or a failure, kept per workspace.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

mod money;

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use ever_pinler_auth::Grants;
use ever_pinler_catalog_api::{Cost, Place};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::env::Env;
use ever_pinler_core::id::KeyId;
use ever_pinler_core::name::TableName;
use ever_pinler_core::principal::{Caller, Principal, Workspace};
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_jobs::Job;
use ever_pinler_mod_toolbox::ToolboxModule;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{ExportSink, Module as _, PlanError};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use ever_pinler_tool_runner_api::{
    BUSY, Found, INPUT_REFUSED, KEY_REFUSED, Outcome, PollRequest, Priced, RunAnswer, RunRequest,
    ToolRunner,
};
use ever_pinler_tool_template::runner;
use ever_pinler_vault::{MasterKeyVault, Vault};
use ever_pinler_workspaces_api::KeyScope;
use sea_orm::prelude::Uuid;
use serde_json::{Value, json};
use tokio::sync::Notify;

/// Stops a call at the moment a test names, until the test lets it go on.
#[derive(Default)]
struct Gate {
    at: Mutex<Option<String>>,
    reached: Notify,
    opened: Notify,
}

impl Gate {
    async fn pass(&self, moment: &str) {
        let is_here = |at: &mut String| at == moment;
        let stops = self.at.lock().expect("the gate").take_if(is_here).is_some();
        if stops {
            self.reached.notify_one();
            self.opened.notified().await;
        }
    }
}

/// Answers runs and questions about work in the order a test wrote them, and counts the calls.
#[derive(Default)]
struct Scripted {
    runs: Mutex<VecDeque<Answer<RunAnswer>>>,
    polls: Mutex<VecDeque<Answer<RunAnswer>>>,
    calls: Mutex<Vec<String>>,
    hangs: AtomicBool,
    gate: Gate,
}

impl Scripted {
    /// Calls get no answer from now on, as when the caller or the server goes away during one.
    fn hang(&self) {
        self.hangs.store(true, Ordering::SeqCst);
    }

    /// The next call of this name, such as `run delta.page-read` or `price delta.page-read`, stops until the test says
    /// [`go_on`](Self::go_on).
    fn stop_at(&self, moment: &str) {
        *self.gate.at.lock().expect("the gate") = Some(moment.to_owned());
    }

    /// Waits until the call stands at the gate.
    async fn stopped(&self) {
        let reached = self.gate.reached.notified();
        let waited = tokio::time::timeout(Duration::from_secs(20), reached).await;
        waited.expect("a call at the gate within 20 seconds");
    }

    fn go_on(&self) {
        self.gate.opened.notify_one();
    }

    fn run_answers(&self, answer: Answer<RunAnswer>) {
        self.runs.lock().expect("the list").push_back(answer);
    }

    fn poll_answers(&self, answer: Answer<RunAnswer>) {
        self.polls.lock().expect("the list").push_back(answer);
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().expect("the list").clone()
    }
}

const fn answer(outcome: Outcome) -> RunAnswer {
    RunAnswer {
        outcome,
        cost: Cost::free(),
        calls: 1,
    }
}

fn found(job: Value) -> Outcome {
    Outcome::Found(Found {
        job: Some(job),
        rows: None,
        total: None,
        next: None,
        raw: None,
    })
}

fn working() -> Outcome {
    Outcome::Working {
        work: "list 1".to_owned(),
        pause_seconds: 5,
    }
}

#[async_trait]
impl ToolRunner for Scripted {
    async fn price(&self, _: &Call, request: RunRequest) -> Answer<Priced> {
        let moment = format!("price {}", request.tool.id);
        self.gate.pass(&moment).await;
        let waits = request.tool.wait.is_some();
        let prepared = runner::prepare(&request).ok();
        let most = prepared.map(|(tool, scope)| runner::priced(&tool, &scope).most);
        Ok(Priced {
            most: most.unwrap_or_else(Cost::free),
            waits,
            longest_seconds: if waits { 1800 } else { 30 },
        })
    }

    async fn run(&self, _: &Call, request: RunRequest) -> Answer<RunAnswer> {
        assert_eq!(request.place, Place::First);
        let open = if request.open.is_empty() {
            String::new()
        } else {
            format!(" {}", Value::Object(request.open.clone()))
        };
        let keys = request.keys.iter();
        let keys: Vec<String> = keys
            .map(|(field, key)| format!(" {field}={}", key.reveal()))
            .collect();
        let keys = keys.concat();
        self.calls
            .lock()
            .expect("the list")
            .push(format!("run {}{open}{keys}", request.tool.id));
        if self.hangs.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        self.gate.pass(&format!("run {}", request.tool.id)).await;
        let next = self.runs.lock().expect("the list").pop_front();
        next.expect("an answer the test wrote")
    }

    async fn poll(&self, _: &Call, request: PollRequest) -> Answer<RunAnswer> {
        self.calls
            .lock()
            .expect("the list")
            .push(format!("poll {}", request.work));
        let next = self.polls.lock().expect("the list").pop_front();
        next.expect("an answer the test wrote")
    }
}

struct Server {
    database: TestDatabase,
    host: TestHost,
    runner: Arc<Scripted>,
    done: Mutex<Vec<ever_pinler_core::id::JobId>>,
}

fn catalog(name: &str) -> String {
    let root = env!("CARGO_MANIFEST_DIR");
    match name {
        "made-up" => format!("{root}/../../contracts/catalog/tests/files/made-up"),
        _ => format!("{root}/tests/catalog"),
    }
}

/// A vault with a key made up for tests, as an operator sets one.
fn vault() -> Arc<dyn Vault> {
    let values = HashMap::from([("PINLER_CREDENTIALS_SECRET".to_owned(), "7a".repeat(32))]);
    let env = Env::from_source(values).declared(&MasterKeyVault::variables());
    let vault = MasterKeyVault::read(&env.expect("its variables")).expect("a key");
    Arc::new(vault)
}

async fn server(name: &str) -> Server {
    serving(name, Some(vault())).await
}

/// A server, without anything to seal keys with when there is no vault, as when its operator set no key.
async fn serving(name: &str, vault: Option<Arc<dyn Vault>>) -> Server {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let values = HashMap::from([("PINLER_CATALOG".to_owned(), catalog(name))]);
    let env = Env::from_source(values).declared(&ToolboxModule.manifest().env);
    let runner = Arc::new(Scripted::default());
    let mut host = TestHost::new(database.app().await)
        .env(env.expect("the setting"))
        .offer::<dyn ToolRunner>(runner.clone());
    if let Some(vault) = vault {
        host = host.vault(vault);
    }
    Server {
        database,
        host,
        runner,
        done: Mutex::default(),
    }
}

impl Server {
    async fn send(&self, caller: &Principal, request: Request<Body>) -> (StatusCode, Value) {
        let answer = self.host.send(&ToolboxModule, Some(caller), request).await;
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 1_000_000)
            .await
            .expect("a body");
        (status, serde_json::from_slice(&body).expect("json"))
    }

    async fn get(&self, workspace: &Workspace, path: &str) -> (StatusCode, Value) {
        let request = Request::get(path).body(Body::empty()).expect("a request");
        self.send(&operator_of(workspace), request).await
    }

    async fn run(&self, workspace: &Workspace, tool: &str, input: Value) -> (StatusCode, Value) {
        let request = Request::post(format!("/v1/toolbox/tools/{tool}/runs"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "input": input }).to_string()))
            .expect("a request");
        self.send(&operator_of(workspace), request).await
    }

    async fn run_job(&self, workspace: &Workspace, job: &str, body: Value) -> (StatusCode, Value) {
        let request = Request::post(format!("/v1/toolbox/jobs/{job}/runs"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .expect("a request");
        self.send(&operator_of(workspace), request).await
    }

    /// Sets the budget as the person who owns the workspace.
    async fn put_budget(&self, workspace: &Workspace, body: Value) -> (StatusCode, Value) {
        let owner = Principal {
            workspace: workspace.clone(),
            caller: Caller::LocalOwner,
        };
        self.put_budget_as(&owner, body).await
    }

    async fn put_budget_as(&self, caller: &Principal, body: Value) -> (StatusCode, Value) {
        let request = Request::put("/v1/toolbox/budget")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .expect("a request");
        self.send(caller, request).await
    }

    async fn put_people(&self, caller: &Principal, body: Value) -> (StatusCode, Value) {
        let request = Request::put("/v1/toolbox/people-search")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .expect("a request");
        self.send(caller, request).await
    }

    async fn connect(&self, workspace: &Workspace, fields: Value) -> (StatusCode, Value) {
        let request = Request::put("/v1/toolbox/connections/social")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "fields": fields }).to_string()))
            .expect("a request");
        self.send(&operator_of(workspace), request).await
    }

    async fn put_own(
        &self,
        workspace: &Workspace,
        service: &str,
        files: Value,
    ) -> (StatusCode, Value) {
        let request = Request::put(format!("/v1/toolbox/own-tools/{service}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "files": files }).to_string()))
            .expect("a request");
        self.send(&operator_of(workspace), request).await
    }

    /// The body of an answer as text, with its type and how it is to be saved.
    async fn file(
        &self,
        workspace: &Workspace,
        path: &str,
    ) -> (StatusCode, String, String, String) {
        let request = Request::get(path).body(Body::empty()).expect("a request");
        let answer = self
            .host
            .send(&ToolboxModule, Some(&operator_of(workspace)), request)
            .await;
        let header_of = |name| {
            let value = answer
                .headers()
                .get(name)
                .and_then(|value| value.to_str().ok());
            value.unwrap_or_default().to_owned()
        };
        let kind = header_of(header::CONTENT_TYPE);
        let saved = header_of(header::CONTENT_DISPOSITION);
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 1_000_000)
            .await
            .expect("a body");
        (
            status,
            kind,
            saved,
            String::from_utf8_lossy(&body).into_owned(),
        )
    }

    /// Starts a request and goes away once its call is being made, as a caller does that closes its connection.
    async fn go_away(&self, request: impl Future<Output = (StatusCode, Value)>) {
        let before = self.runner.calls().len();
        let called = async {
            while self.runner.calls().len() == before {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let called = tokio::time::timeout(Duration::from_secs(20), called);
        let answered = tokio::select! {
            answered = request => Some(answered),
            waited = called => {
                waited.expect("a call within 20 seconds");
                None
            }
        };
        assert_eq!(answered, None, "the call was to hang");
    }

    /// Does the jobs that were queued and are not done yet, the oldest first, whenever they are due, and gives back how
    /// many were done in all. A job that was taken back is not done.
    async fn work(&self, _: usize) -> usize {
        let done = self.done.lock().expect("the list").clone();
        let jobs: Vec<Job> = self
            .host
            .jobs()
            .into_iter()
            .filter(|job| !done.contains(&job.id))
            .collect();
        let cx = self.host.context(&ToolboxModule);
        for job in &jobs {
            self.done.lock().expect("the list").push(job.id);
            let declared = ToolboxModule
                .jobs()
                .into_iter()
                .find(|one| one.kind == job.kind);
            let declared = declared.expect("a declared kind");
            declared.handler.run(&cx, job).await.expect("done");
        }
        self.done.lock().expect("the list").len()
    }
}

#[tokio::test]
async fn a_short_run_answers_its_result_and_is_kept_in_its_workspace() {
    let server = server("own").await;
    let [acme, birch] = two_workspaces();
    let page = json!({ "title": "About Example", "text": "Example makes examples." });
    server.runner.run_answers(Ok(answer(found(page.clone()))));
    let input = json!({ "url": "https://example.com/about" });
    let (status, run) = server.run(&acme, "delta.page-read", input.clone()).await;
    assert_eq!(status, StatusCode::OK, "{run}");
    let expected = json!({
        "id": run["id"],
        "tool": "delta.page-read",
        "job": "page.text.read",
        "service": "delta",
        "key": "none",
        "state": "found",
        "input": input,
        "result": page,
        "rows": null,
        "total": null,
        "next": null,
        "raw": null,
        "costUsd": 0.0,
        "cost": [],
        "calls": 1,
        "error": null,
        "personal": false,
        "startedAt": "2026-03-02T09:00:00.000Z",
        "finishedAt": "2026-03-02T09:00:00.000Z",
        "keepUntil": "2026-05-31T09:00:00.000Z",
        "tried": [],
        "nextTools": [],
        "leftOut": [],
        "mostUsd": null,
    });
    assert_eq!(run, expected);

    let path = format!("/v1/toolbox/runs/{}", run["id"].as_str().expect("an id"));
    assert_eq!(
        server.get(&acme, &path).await,
        (StatusCode::OK, expected.clone())
    );
    assert_eq!(
        server.get(&acme, "/v1/toolbox/runs").await,
        (StatusCode::OK, json!([expected]))
    );
    let (status, theirs) = server.get(&birch, &path).await;
    assert_eq!(
        (status, &theirs["message"]),
        (StatusCode::NOT_FOUND, &json!("Run was not found."))
    );
    assert_eq!(
        server.get(&birch, "/v1/toolbox/runs").await,
        (StatusCode::OK, json!([]))
    );
    let kinds: Vec<String> = server
        .host
        .jobs()
        .iter()
        .map(|job| job.kind.to_string())
        .collect();
    assert_eq!(
        kinds,
        ["erase-runs", "end-lost-run"],
        "nothing goes on in the background, the run is looked at once its call must have ended"
    );
    let erase = &server.host.jobs()[0];
    assert_eq!(
        erase.record,
        Some(acme.id.uuid()),
        "one job for the workspace"
    );
}

#[tokio::test]
async fn a_short_run_whose_caller_went_away_ends_as_stopped_with_its_outcome_unknown() {
    let server = server("own").await;
    let [acme, _] = two_workspaces();
    server.runner.hang();
    let input = json!({ "url": "https://example.com/about" });
    server
        .go_away(server.run(&acme, "delta.page-read", input))
        .await;
    assert_eq!(server.runner.calls(), ["run delta.page-read"]);
    let (_, runs) = server.get(&acme, "/v1/toolbox/runs").await;
    assert_eq!(runs[0]["state"], "working");
    server.work(0).await;
    let (_, runs) = server.get(&acme, "/v1/toolbox/runs").await;
    let error = &runs[0]["error"];
    assert_eq!(
        (&runs[0]["state"], &error["code"]),
        (&json!("failed"), &json!("stopped"))
    );
    let said = error["message"].as_str().expect("a sentence");
    assert!(
        said.contains("whether the service did the work is not known"),
        "{said}"
    );
    assert_eq!(
        server.runner.calls(),
        ["run delta.page-read"],
        "never called again"
    );
}

#[tokio::test]
async fn nothing_found_is_told_apart_from_a_failure() {
    let server = server("own").await;
    let [acme, _] = two_workspaces();
    let input = json!({ "url": "https://example.com/gone" });
    server.runner.run_answers(Ok(answer(Outcome::Nothing)));
    let (status, missed) = server.run(&acme, "delta.page-read", input.clone()).await;
    assert_eq!(
        (status, &missed["state"], &missed["error"]),
        (StatusCode::OK, &json!("nothing"), &Value::Null)
    );

    let busy = CallError::permanent(BUSY, "503 from delta.test").person("Down for a while.");
    server.runner.run_answers(Err(busy));
    let (status, failed) = server.run(&acme, "delta.page-read", input).await;
    assert_eq!(
        (status, &failed["state"]),
        (StatusCode::OK, &json!("failed"))
    );
    let error = json!({ "code": "busy", "message": "The service is busy. Try again later. It said: Down for a while." });
    assert_eq!(failed["error"], error);
    assert_eq!(server.runner.calls().len(), 2);
}

#[tokio::test]
async fn the_input_is_checked_and_a_service_that_needs_a_key_is_not_called() {
    let server = server("made-up").await;
    let [acme, _] = two_workspaces();
    let (status, refused) = server.run(&acme, "gamma.list-build", json!({})).await;
    assert_eq!(
        (status, &refused["message"]),
        (
            StatusCode::BAD_REQUEST,
            &json!("Check the input of the tool.")
        )
    );
    let input = json!({ "domain": "example.com", "fullName": "Jane Roe" });
    let (status, refused) = server.run(&acme, "alpha.email-find", input).await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert_eq!(refused["message"], "Connect your own key for Alpha first.");
    assert_eq!(server.runner.calls(), Vec::<String>::new());
    assert_eq!(server.get(&acme, "/v1/toolbox/runs").await.1, json!([]));
}

#[tokio::test]
async fn long_work_goes_on_in_the_background_until_it_is_done() {
    let server = server("made-up").await;
    let [acme, _] = two_workspaces();
    let (status, run) = server
        .run(&acme, "gamma.list-build", json!({ "trade": "bakery" }))
        .await;
    assert_eq!(
        (status, &run["state"]),
        (StatusCode::ACCEPTED, &json!("working")),
        "{run}"
    );
    assert_eq!(run["input"], json!({ "trade": "bakery", "limit": 100 }));
    let path = format!("/v1/toolbox/runs/{}", run["id"].as_str().expect("an id"));

    server.runner.run_answers(Ok(answer(working())));
    let done = server.work(0).await;
    assert_eq!(server.runner.calls(), ["run gamma.list-build"]);
    server.runner.poll_answers(Ok(answer(working())));
    let done = server.work(done).await;
    let rows = json!([{ "name": "Roe Bakery", "domain": "roe.example.com" }]);
    server.runner.poll_answers(Ok(answer(found(rows.clone()))));
    let done = server.work(done).await;
    assert_eq!(server.work(done).await, done, "nothing is left to do");
    assert_eq!(
        server.runner.calls(),
        ["run gamma.list-build", "poll list 1", "poll list 1"]
    );

    let (_, run) = server.get(&acme, &path).await;
    assert_eq!(
        (&run["state"], &run["result"], &run["calls"]),
        (&json!("found"), &rows, &json!(3))
    );
    let kinds: Vec<String> = server
        .host
        .jobs()
        .iter()
        .map(|job| job.kind.to_string())
        .collect();
    assert_eq!(
        kinds,
        ["erase-runs", "run-tool", "ask-about-work", "ask-about-work"]
    );

    let first = server.host.jobs().remove(1);
    let cx = server.host.context(&ToolboxModule);
    let declared = ToolboxModule.jobs().remove(0);
    declared.handler.run(&cx, &first).await.expect("done");
    assert_eq!(server.runner.calls().len(), 3, "a run is never made twice");
}

fn paid(outcome: Outcome) -> RunAnswer {
    costing(outcome, 0.01)
}

const fn costing(outcome: Outcome, usd: f64) -> RunAnswer {
    RunAnswer {
        outcome,
        cost: Cost {
            usd: Some(usd),
            amounts: Vec::new(),
            own: Vec::new(),
        },
        calls: 1,
    }
}

#[tokio::test]
async fn a_job_asks_the_next_tool_after_a_miss_and_names_what_it_left() {
    let server = server("own").await;
    let [acme, _] = two_workspaces();
    let page = json!({ "title": "À propos", "text": "Exemple fait des exemples." });
    server.runner.run_answers(Ok(answer(Outcome::Nothing)));
    server.runner.run_answers(Ok(paid(found(page.clone()))));
    let input = json!({ "url": "https://example.com/about", "language": "fr" });
    let body = json!({ "input": input });
    let (status, run) = server.run_job(&acme, "page.text.read", body).await;
    assert_eq!(status, StatusCode::OK, "{run}");
    let asked = server.runner.calls();
    assert_eq!(asked, ["run delta.page-read", "run epsilon.page-read"]);
    let tried =
        json!([{ "tool": "delta.page-read", "state": "nothing", "costUsd": 0.0, "calls": 1 }]);
    let picked = (&run["tool"], &run["service"], &run["state"], &run["result"]);
    assert_eq!(
        picked,
        (
            &json!("epsilon.page-read"),
            &json!("epsilon"),
            &json!("found"),
            &page
        )
    );
    let explained = (
        &run["tried"],
        &run["nextTools"],
        &run["leftOut"],
        &run["costUsd"],
        &run["calls"],
    );
    assert_eq!(
        explained,
        (&tried, &json!([]), &json!([]), &json!(0.01), &json!(2))
    );
    assert_eq!(
        (&run["job"], &run["input"]),
        (&json!("page.text.read"), &input)
    );
}

#[tokio::test]
async fn a_failing_service_passes_the_job_on_and_a_mistake_in_the_input_ends_it() {
    let server = server("own").await;
    let [acme, _] = two_workspaces();
    let busy = CallError::permanent(BUSY, "the service answered 503");
    server.runner.run_answers(Err(busy));
    server.runner.run_answers(Ok(paid(Outcome::Nothing)));
    let body = json!({ "input": { "url": "https://example.com/" } });
    let (status, run) = server.run_job(&acme, "page.text.read", body.clone()).await;
    assert_eq!((status, &run["state"]), (StatusCode::OK, &json!("nothing")));
    let left = &run["tried"][0];
    let why = (
        &left["tool"],
        &left["state"],
        &left["code"],
        &left["reason"],
    );
    let sentence = json!("The service is busy. Try again later.");
    assert_eq!(
        why,
        (
            &json!("delta.page-read"),
            &json!("failed"),
            &json!("busy"),
            &sentence
        )
    );
    let refused = CallError::permanent(INPUT_REFUSED, "the address is not valid");
    server.runner.run_answers(Err(refused));
    let (status, run) = server.run_job(&acme, "page.text.read", body).await;
    let ended = (&run["state"], &run["error"]["code"], &run["nextTools"]);
    assert_eq!(
        (status, ended),
        (
            StatusCode::OK,
            (&json!("failed"), &json!("input_refused"), &json!([]))
        )
    );
    let asked = server.runner.calls();
    let expected = [
        "run delta.page-read",
        "run epsilon.page-read",
        "run delta.page-read",
    ];
    assert_eq!(
        asked, expected,
        "the next tool is not asked after a mistake in the input"
    );
}

#[tokio::test]
async fn the_highest_price_and_the_order_of_the_caller_choose_the_tools() {
    let server = server("own").await;
    let [acme, _] = two_workspaces();
    let input = json!({ "url": "https://example.com/" });
    server.runner.run_answers(Ok(answer(Outcome::Nothing)));
    let cheap = json!({ "input": input, "mostUsd": 0.0 });
    let (status, run) = server.run_job(&acme, "page.text.read", cheap).await;
    let ended = (&run["state"], &run["tried"], &run["mostUsd"]);
    assert_eq!(
        (status, ended),
        (StatusCode::OK, (&json!("nothing"), &json!([]), &json!(0.0)))
    );
    let page = json!({ "title": "Example", "text": "Example." });
    server.runner.run_answers(Ok(paid(found(page))));
    let named = json!({ "input": input, "tools": ["epsilon.page-read"] });
    let (_, run) = server.run_job(&acme, "page.text.read", named).await;
    assert_eq!(
        (&run["tool"], &run["leftOut"]),
        (&json!("epsilon.page-read"), &json!([]))
    );
    let asked = server.runner.calls();
    assert_eq!(asked, ["run delta.page-read", "run epsilon.page-read"]);
    let too_dear = json!({ "input": input, "tools": ["epsilon.page-read"], "mostUsd": 0.001 });
    let (status, refused) = server.run_job(&acme, "page.text.read", too_dear).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::CONFLICT, &json!("no_tool"))
    );
    let (status, _) = server
        .run_job(&acme, "page.unknown", json!({ "input": input }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, wrong) = server
        .run_job(&acme, "page.text.read", json!({ "input": {} }))
        .await;
    assert_eq!(wrong["message"], "Check the input of the job.");
    assert_eq!(server.runner.calls().len(), 2, "no call for a refused run");
}

#[tokio::test]
async fn a_run_that_could_pass_the_budget_is_refused_before_it_starts() {
    let server = server("own").await;
    let [acme, _] = two_workspaces();
    let (status, budget) = server.put_budget(&acme, json!({ "dayUsd": 0.015 })).await;
    let limit = &budget["limits"][0];
    let set = (
        &limit["holder"],
        &limit["dayUsd"],
        &limit["monthUsd"],
        &budget["spentTodayUsd"],
    );
    assert_eq!(
        (status, set),
        (
            StatusCode::OK,
            (
                &json!("workspace"),
                &json!(0.015),
                &json!(null),
                &json!(0.0)
            )
        )
    );
    let page = json!({ "title": "Example", "text": "Example." });
    server.runner.run_answers(Ok(paid(found(page))));
    let body =
        json!({ "input": { "url": "https://example.com/" }, "tools": ["epsilon.page-read"] });
    let (status, run) = server.run_job(&acme, "page.text.read", body.clone()).await;
    assert_eq!(status, StatusCode::OK, "{run}");
    let (_, budget) = server.get(&acme, "/v1/toolbox/budget").await;
    assert_eq!(
        (&budget["spentTodayUsd"], &budget["spentThisMonthUsd"]),
        (&json!(0.01), &json!(0.01))
    );
    let (status, refused) = server.run_job(&acme, "page.text.read", body).await;
    let sentence = json!("This run could pass the budget of the workspace for today.");
    assert_eq!(
        (status, &refused["code"], &refused["message"]),
        (StatusCode::CONFLICT, &json!("over_budget"), &sentence)
    );
    server.runner.run_answers(Ok(answer(Outcome::Nothing)));
    let (status, _) = server
        .run(
            &acme,
            "delta.page-read",
            json!({ "url": "https://example.com/" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "a free run passes no budget");
    assert_eq!(
        server.runner.calls(),
        ["run epsilon.page-read", "run delta.page-read"]
    );
    let (_, wrong) = server.put_budget(&acme, json!({ "dayUsd": -1 })).await;
    assert_eq!(wrong["message"], "Check the budget.");
    let (_, gone) = server.put_budget(&acme, json!({})).await;
    assert_eq!(gone["limits"], json!([]));
}

#[tokio::test]
async fn a_run_holds_its_highest_price_until_it_ends_and_keeps_it_when_its_outcome_is_unknown() {
    let server = server("own").await;
    let [acme, _] = two_workspaces();
    server.put_budget(&acme, json!({ "dayUsd": 0.015 })).await;
    let body =
        json!({ "input": { "url": "https://example.com/" }, "tools": ["epsilon.page-read"] });
    server.runner.run_answers(Ok(answer(Outcome::Nothing)));
    let (status, run) = server.run_job(&acme, "page.text.read", body.clone()).await;
    assert_eq!((status, &run["state"]), (StatusCode::OK, &json!("nothing")));
    let spent = async || server.get(&acme, "/v1/toolbox/budget").await.1["spentTodayUsd"].clone();
    assert_eq!(
        spent().await,
        json!(0.0),
        "a run that ended lets go of what it held"
    );
    server.runner.hang();
    server
        .go_away(server.run_job(&acme, "page.text.read", body.clone()))
        .await;
    assert_eq!(
        spent().await,
        json!(0.01),
        "a run going on holds the most it may cost"
    );
    let (status, refused) = server.run_job(&acme, "page.text.read", body).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::CONFLICT, &json!("over_budget"))
    );
    server.work(0).await;
    assert_eq!(
        spent().await,
        json!(0.01),
        "a run whose outcome is not known keeps it"
    );
    assert_eq!(
        server.runner.calls().len(),
        2,
        "the refused run called nobody"
    );
}

#[tokio::test]
async fn the_result_of_a_run_comes_as_a_file() {
    let server = server("own").await;
    let [acme, birch] = two_workspaces();
    let page = json!({ "title": "About, Example", "text": "Example makes examples." });
    server.runner.run_answers(Ok(answer(found(page.clone()))));
    let (_, run) = server
        .run(
            &acme,
            "delta.page-read",
            json!({ "url": "https://example.com/about" }),
        )
        .await;
    let id = run["id"].as_str().expect("an id");
    let (status, kind, saved, text) = server
        .file(&acme, &format!("/v1/toolbox/runs/{id}/file?form=csv"))
        .await;
    assert_eq!(
        (status, kind.as_str()),
        (StatusCode::OK, "text/csv; charset=utf-8")
    );
    assert_eq!(saved, format!("attachment; filename=\"run-{id}.csv\""));
    assert_eq!(
        text,
        "text,title\r\nExample makes examples.,\"About, Example\"\r\n"
    );
    let (_, kind, _, text) = server
        .file(&acme, &format!("/v1/toolbox/runs/{id}/file"))
        .await;
    let read: Value = serde_json::from_str(&text).expect("json");
    assert_eq!((kind.as_str(), read), ("application/json", page));
    let (status, ..) = server
        .file(&birch, &format!("/v1/toolbox/runs/{id}/file"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

const ZETA: &str = "kind: provider
version: 1
id: zeta
title: Zeta
about: A reader of pages that one workspace describes itself.
home: https://zeta.test
docs: https://zeta.test/docs
areas: [web]
origin: https://api.zeta.test
access: { way: none }
terms: { resale: unclear, source: https://zeta.test/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

const ZETA_READ: &str = "kind: tool
version: 1
id: zeta.page-read
does: page.text.read
title: Read a page with Zeta
about: Gives the title and the text of a public page.
effect: read
input: { type: object, required: [url], properties: { url: { type: string } } }
request: { method: GET, path: /read, query: { url: \"${input.url}\" } }
answer: { form: json, empty: \"page == null\", job: { title: page.title, text: page.text } }
price: { per: free, source: https://zeta.test/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

#[tokio::test]
async fn a_workspace_runs_the_tools_it_describes_itself_and_nobody_else_sees_them() {
    let server = server("own").await;
    let [acme, birch] = two_workspaces();
    let files = json!({
        "providers/zeta/provider.yaml": ZETA,
        "providers/zeta/tools/page-read.yaml": ZETA_READ
    });
    let (status, service) = server.put_own(&acme, "zeta", files.clone()).await;
    assert_eq!(
        (status, &service["tools"]),
        (StatusCode::OK, &json!(["zeta.page-read"])),
        "{service}"
    );
    let (_, listed) = server.get(&acme, "/v1/toolbox/tools?q=zeta").await;
    let ids: Vec<&Value> = listed
        .as_array()
        .expect("a list")
        .iter()
        .map(|tool| &tool["id"])
        .collect();
    assert_eq!(ids, [&json!("zeta.page-read")]);
    let (_, theirs) = server.get(&birch, "/v1/toolbox/tools?q=zeta").await;
    assert_eq!(theirs, json!([]));
    let page = json!({ "title": "Example", "text": "Example." });
    server.runner.run_answers(Ok(answer(found(page))));
    let input = json!({ "url": "https://example.com/" });
    let (status, run) = server.run(&acme, "zeta.page-read", input.clone()).await;
    assert_eq!((status, &run["service"]), (StatusCode::OK, &json!("zeta")));
    let (status, _) = server.run(&birch, "zeta.page-read", input).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(server.runner.calls(), ["run zeta.page-read"]);
    let (_, listed) = server.get(&acme, "/v1/toolbox/own-tools").await;
    assert_eq!(
        (&listed[0]["service"], &listed[0]["files"]),
        (&json!("zeta"), &files)
    );
    let request = Request::delete("/v1/toolbox/own-tools/zeta")
        .body(Body::empty())
        .expect("a request");
    let gone = server
        .host
        .send(&ToolboxModule, Some(&operator_of(&acme)), request)
        .await;
    assert_eq!(gone.status(), StatusCode::NO_CONTENT);
    let (status, _) = server.get(&acme, "/v1/toolbox/tools/zeta.page-read").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_files_of_a_service_are_checked_and_each_problem_names_its_file() {
    let server = server("own").await;
    let [acme, _] = two_workspaces();
    let broken = ZETA_READ.replace("does: page.text.read", "does: page.nowhere");
    let files = json!({
        "providers/zeta/provider.yaml": ZETA,
        "providers/zeta/tools/page-read.yaml": broken,
        "providers/other/tools/x.yaml": "kind: tool"
    });
    let (status, refused) = server.put_own(&acme, "zeta", files).await;
    assert_eq!(
        (status, &refused["message"]),
        (
            StatusCode::BAD_REQUEST,
            &json!("Check the files of the service.")
        ),
        "{refused}"
    );
    let paths: Vec<&str> = refused["errors"]
        .as_array()
        .expect("problems")
        .iter()
        .filter_map(|one| one["path"].as_str())
        .collect();
    assert_eq!(paths, ["providers/other/tools/x.yaml"]);
    let wrong_job = json!({
        "providers/zeta/provider.yaml": ZETA,
        "providers/zeta/tools/page-read.yaml": ZETA_READ.replace("does: page.text.read", "does: page.nowhere")
    });
    let (_, refused) = server.put_own(&acme, "zeta", wrong_job).await;
    let problem = &refused["errors"][0];
    let named = (&problem["path"], &problem["message"]);
    assert_eq!(
        named,
        (
            &json!("providers/zeta/tools/page-read.yaml: does"),
            &json!("names no job of the catalog")
        )
    );
    let taken = json!({ "providers/delta/provider.yaml": ZETA.replace("zeta", "delta") });
    let (_, refused) = server.put_own(&acme, "delta", taken).await;
    let message = &refused["errors"][0]["message"];
    assert_eq!(
        message,
        "delta is a service of the catalog; choose another name"
    );
}

const OPENAPI: &str = r##"openapi: 3.1.0
info: { title: Zeta Pages, description: "Reads public pages. Made up for tests." }
servers: [{ url: "https://api.zeta.test/v2/" }]
security: [{ token: [] }]
components:
  securitySchemes:
    token: { type: apiKey, in: header, name: X-Zeta-Key }
  parameters:
    Language: { name: lang, in: query, schema: { type: string, enum: [en, de] } }
paths:
  /pages/{pageId}:
    parameters: [{ $ref: "#/components/parameters/Language" }]
    get:
      operationId: getPage
      summary: Read a page
      parameters:
        - { name: pageId, in: path, required: true, schema: { type: string } }
        - { name: X-Zeta-Key, in: header, schema: { type: string } }
        - { name: session, in: cookie, schema: { type: string } }
      responses: { "200": { content: { application/json: { schema: { type: object } } } } }
  /pages:
    post:
      summary: Save a page
      requestBody:
        required: true
        content:
          application/json:
            schema: { type: object, required: [url], properties: { url: { type: string, format: uri }, tags: { type: array } } }
      responses: { "201": { description: Saved } }
"##;

#[tokio::test]
async fn an_openapi_document_becomes_a_draft_that_is_written_like_any_files() {
    let server = server("own").await;
    let [acme, _] = two_workspaces();
    let body = json!({ "openapi": OPENAPI, "areas": ["web"] });
    let request = Request::post("/v1/toolbox/own-tools/zeta/draft")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .expect("a request");
    let (status, draft) = server.send(&operator_of(&acme), request).await;
    assert_eq!(status, StatusCode::OK, "{draft}");
    let files = draft["files"].as_object().expect("files");
    let paths: Vec<&String> = files.keys().collect();
    let expected = [
        "providers/zeta/provider.yaml",
        "providers/zeta/tools/get-page.yaml",
        "providers/zeta/tools/post-pages.yaml",
    ];
    assert_eq!(paths, expected);
    assert_eq!(
        draft["left"],
        json!(["get-page: the cookie value session is not sent."])
    );
    let read = files["providers/zeta/tools/get-page.yaml"]
        .as_str()
        .expect("a file");
    assert!(read.contains("/pages/${input.pageId}"), "{read}");
    assert!(
        read.contains("lang: ${input.lang}") || read.contains("lang: \"${input.lang}\""),
        "{read}"
    );
    assert!(
        !read.contains("X-Zeta-Key"),
        "the key is sent by the service, never by an input: {read}"
    );
    let (status, service) = server.put_own(&acme, "zeta", draft["files"].clone()).await;
    let tools = json!(["zeta.get-page", "zeta.post-pages"]);
    assert_eq!(
        (status, &service["tools"]),
        (StatusCode::OK, &tools),
        "{service}"
    );
    let (_, tool) = server.get(&acme, "/v1/toolbox/tools/zeta.post-pages").await;
    let input = &tool["input"];
    assert_eq!(
        (&tool["effect"], &input["required"]),
        (&json!("write"), &json!(["url"])),
        "{tool}"
    );

    let relative = OPENAPI.replace("https://api.zeta.test/v2/", "/v2");
    let body = json!({ "openapi": relative, "areas": ["web"] });
    let request = Request::post("/v1/toolbox/own-tools/zeta/draft")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .expect("a request");
    let (status, refused) = server.send(&operator_of(&acme), request).await;
    let sentence = json!("Give the address the calls go to, such as https://api.example.com/v1.");
    assert_eq!(
        (status, &refused["message"]),
        (StatusCode::BAD_REQUEST, &sentence)
    );
}

#[tokio::test]
async fn a_recipe_shows_its_plan_and_highest_price_before_it_runs() {
    let server = server("made-up").await;
    let [acme, _] = two_workspaces();
    let (_, recipes) = server.get(&acme, "/v1/toolbox/recipes").await;
    assert_eq!(
        (&recipes[0]["id"], &recipes[0]["steps"][1]["each"]),
        (&json!("lead-list"), &json!("companies.rows[?domain]"))
    );
    let plan_of = async |body: Value| {
        let request = Request::post("/v1/toolbox/recipes/lead-list/plan")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .expect("a request");
        server.send(&operator_of(&acme), request).await
    };
    let (status, plan) =
        plan_of(json!({ "input": { "trade": "bakery", "person": "Jane Roe" } })).await;
    assert_eq!(status, StatusCode::OK, "{plan}");
    let expected = json!({
        "recipe": "lead-list",
        "sample": false,
        "steps": [
            { "id": "companies", "title": "Find the companies", "job": "company.profile.search", "tool": "gamma.list-build",
              "needsKey": false, "each": false, "calls": 1, "mostUsd": 0.0, "optional": false },
            { "id": "emails", "title": "Find the emails", "job": "people.email.find", "tool": "alpha.email-find",
              "needsKey": true, "each": true, "calls": 20, "mostUsd": 0.4, "optional": true }
        ],
        "calls": 21,
        "mostUsd": 0.4,
        "canRun": true
    });
    assert_eq!(plan, expected);
    let (_, sample) = plan_of(json!({ "sample": true })).await;
    assert_eq!(
        (&sample["calls"], &sample["mostUsd"]),
        (&json!(6), &json!(0.1))
    );
    let (status, refused) = plan_of(json!({ "input": { "trade": "bakery" } })).await;
    assert_eq!(
        (status, &refused["message"]),
        (
            StatusCode::BAD_REQUEST,
            &json!("Check the input of the recipe.")
        )
    );
    assert_eq!(
        server.runner.calls(),
        Vec::<String>::new(),
        "a plan calls nobody"
    );
}

const ZETA_PEOPLE: &str = "kind: provider
version: 1
id: zeta
title: Zeta
about: A finder of work emails that one workspace describes itself.
home: https://zeta.test
docs: https://zeta.test/docs
areas: [people]
origin: https://api.zeta.test
access: { way: none }
terms: { resale: unclear, source: https://zeta.test/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

const ZETA_EMAIL: &str = "kind: tool
version: 1
id: zeta.email-find
does: people.email.find
title: Find a work email with Zeta
about: Finds the work email of a person at a company.
effect: read
personal: true
input: { type: object, required: [domain], properties: { domain: { type: string }, fullName: { type: string } } }
request: { method: GET, path: /email, query: { domain: \"${input.domain}\", name: \"${input.fullName}\" } }
answer: { form: json, empty: \"email == null\", job: { email: email } }
price: { per: hit, amount: 1, unit: call, usd: 0.01, source: https://zeta.test/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

#[tokio::test]
async fn tools_and_jobs_about_persons_are_refused_until_an_owner_turns_them_on() {
    let server = server("made-up").await;
    let [acme, _] = two_workspaces();
    let files = json!({ "providers/zeta/provider.yaml": ZETA_PEOPLE, "providers/zeta/tools/email-find.yaml": ZETA_EMAIL });
    let (status, service) = server.put_own(&acme, "zeta", files).await;
    assert_eq!(status, StatusCode::OK, "{service}");
    let input = json!({ "domain": "roe.test", "fullName": "Jane Roe" });
    let (status, refused) = server.run(&acme, "zeta.email-find", input.clone()).await;
    let off = json!("people_search_off");
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::CONFLICT, &off),
        "{refused}"
    );
    let (status, refused) = server
        .run_job(&acme, "people.email.find", json!({ "input": input }))
        .await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::CONFLICT, &off),
        "{refused}"
    );
    assert_eq!(server.runner.calls(), Vec::<String>::new());
    assert_eq!(server.get(&acme, "/v1/toolbox/runs").await.1, json!([]));
    let purpose = "Find the work addresses of buyers who asked us for a demo.";
    let owner = operator_of(&acme);
    let (status, switch) = server
        .put_people(&owner, json!({ "on": true, "purpose": purpose }))
        .await;
    assert_eq!(
        (status, &switch["on"]),
        (StatusCode::OK, &json!(true)),
        "{switch}"
    );
    let email = json!({ "email": "jane@roe.test" });
    server.runner.run_answers(Ok(answer(found(email.clone()))));
    let (status, run) = server.run(&acme, "zeta.email-find", input.clone()).await;
    assert_eq!((status, &run["result"]), (StatusCode::OK, &email), "{run}");
    assert_eq!(run["personal"], json!(true), "{run}");
    server.runner.run_answers(Ok(answer(found(email.clone()))));
    let (status, run) = server
        .run_job(&acme, "people.email.find", json!({ "input": input }))
        .await;
    assert_eq!(
        (status, &run["tool"]),
        (StatusCode::OK, &json!("zeta.email-find")),
        "{run}"
    );

    let (status, switch) = server.put_people(&owner, json!({ "on": false })).await;
    assert_eq!(
        (status, &switch["on"]),
        (StatusCode::OK, &json!(false)),
        "{switch}"
    );
    let (status, refused) = server.run(&acme, "zeta.email-find", input).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::CONFLICT, &off),
        "{refused}"
    );
    assert_eq!(
        server.runner.calls(),
        ["run zeta.email-find", "run zeta.email-find"]
    );
}

#[tokio::test]
async fn people_search_is_turned_on_with_a_purpose_and_each_change_is_kept() {
    let server = server("made-up").await;
    let [acme, birch] = two_workspaces();
    let off = json!({ "on": false, "purpose": null, "changes": [] });
    assert_eq!(
        server.get(&acme, "/v1/toolbox/people-search").await,
        (StatusCode::OK, off.clone())
    );
    let owner = operator_of(&acme);
    for body in [
        json!({ "on": true }),
        json!({ "on": true, "purpose": "leads" }),
    ] {
        let (status, refused) = server.put_people(&owner, body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(
            refused["message"],
            json!("Name the purpose of people search.")
        );
        assert_eq!(refused["errors"][0]["path"], json!("purpose"), "{refused}");
    }
    let (status, unchanged) = server.put_people(&owner, json!({ "on": false })).await;
    assert_eq!(
        (status, unchanged),
        (StatusCode::OK, off.clone()),
        "off stays off"
    );

    let purpose = "Find the work addresses of buyers who asked us for a demo.";
    let on = json!({ "on": true, "purpose": format!("  {purpose} ") });
    let (status, switch) = server.put_people(&owner, on.clone()).await;
    assert_eq!(status, StatusCode::OK, "{switch}");
    assert_eq!(
        (&switch["on"], &switch["purpose"]),
        (&json!(true), &json!(purpose))
    );
    let change = &switch["changes"][0];
    assert_eq!(
        (&change["on"], &change["purpose"], &change["changedBy"]),
        (&json!(true), &json!(purpose), &json!("operator"))
    );
    assert!(change["changedAt"].is_string(), "{change}");
    let (_, again) = server.put_people(&owner, on).await;
    assert_eq!(again, switch, "saying the same again changes nothing");

    let (_, switched_off) = server.put_people(&owner, json!({ "on": false })).await;
    let changes = switched_off["changes"].as_array().expect("changes");
    let kinds: Vec<(&Value, &Value)> = changes
        .iter()
        .map(|one| (&one["on"], &one["purpose"]))
        .collect();
    assert_eq!(
        kinds,
        [
            (&json!(false), &json!(null)),
            (&json!(true), &json!(purpose))
        ]
    );
    assert_eq!(
        (&switched_off["on"], &switched_off["purpose"]),
        (&json!(false), &json!(null))
    );
    assert_eq!(
        server.get(&birch, "/v1/toolbox/people-search").await,
        (StatusCode::OK, off)
    );
}

#[tokio::test]
async fn a_recipe_runs_its_steps_in_the_background_and_leaves_out_a_step_about_persons() {
    let server = server("made-up").await;
    let [acme, birch] = two_workspaces();
    let files = json!({ "providers/zeta/provider.yaml": ZETA_PEOPLE, "providers/zeta/tools/email-find.yaml": ZETA_EMAIL });
    let (status, service) = server.put_own(&acme, "zeta", files).await;
    assert_eq!(status, StatusCode::OK, "{service}");
    let roe = json!({ "name": "Roe Bakery", "domain": "roe.test" });
    let companies =
        json!([roe, { "name": "Doe Foods" }, roe, { "name": "Poe Pies", "domain": "poe.test" }]);
    server.runner.run_answers(Ok(answer(found(companies))));
    let request = Request::post("/v1/toolbox/recipes/lead-list/runs")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "input": { "trade": "bakery", "person": "Jane Roe" } }).to_string(),
        ))
        .expect("a request");
    let (status, started) = server.send(&operator_of(&acme), request).await;
    assert_eq!(
        (status, &started["state"]),
        (StatusCode::ACCEPTED, &json!("working")),
        "{started}"
    );
    let mut done = 0;
    for _ in 0..4 {
        done = server.work(done).await;
    }
    let path = format!(
        "/v1/toolbox/recipe-runs/{}",
        started["id"].as_str().expect("an id")
    );
    let (_, run) = server.get(&acme, &path).await;
    let rows = json!([
        { "name": "Roe Bakery", "domain": "roe.test", "contact": null },
        { "name": "Doe Foods", "contact": null },
        { "name": "Poe Pies", "domain": "poe.test", "contact": null }
    ]);
    assert_eq!(
        (&run["state"], &run["result"]),
        (&json!("done"), &rows),
        "{run}"
    );
    assert_eq!((&run["calls"], &run["mostUsd"]), (&json!(1), &json!(0.2)));
    let notes = run["notes"].as_array().expect("notes");
    let said = json!("Find the emails: people search is off in this workspace");
    assert!(notes.contains(&said), "{notes:?}");
    assert_eq!(
        server.runner.calls(),
        ["run gamma.list-build"],
        "no tool about persons is asked"
    );
    assert_eq!(
        run["runs"].as_array().map(Vec::len),
        Some(1),
        "every call is a run in the history"
    );
    let (status, _) = server.get(&birch, &path).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn only_an_owner_turns_people_search_on_and_an_integration_key_reads_it() {
    let server = server("made-up").await;
    let [acme, _] = two_workspaces();
    let key = |scope: KeyScope| Principal {
        caller: Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(7)),
            scopes: BTreeSet::from([scope.name()]),
        },
        ..operator_of(&acme)
    };
    let guarded = async |caller: &Principal, request: Request<Body>| {
        let grants = Grants::new(KeyScope::declared(), Vec::new());
        let host = &server.host;
        let answer = host.send_guarded(&ToolboxModule, grants, Some(caller), request);
        let answer = answer.await;
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 100_000).await.expect("a body");
        (
            status,
            serde_json::from_slice::<Value>(&body).expect("json"),
        )
    };
    let on = json!({ "on": true, "purpose": "Find the work addresses of buyers who asked us for a demo." });
    for scope in [KeyScope::Read, KeyScope::Research] {
        let request = Request::put("/v1/toolbox/people-search")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(on.to_string()))
            .expect("a request");
        let (status, refused) = guarded(&key(scope), request).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{scope:?} {refused}");
    }
    let read = Request::get("/v1/toolbox/people-search").body(Body::empty());
    let (status, switch) = guarded(&key(KeyScope::Read), read.expect("a request")).await;
    assert_eq!(
        (status, &switch["on"]),
        (StatusCode::OK, &json!(false)),
        "{switch}"
    );
}

const SOCIAL: &str = "kind: provider
version: 1
id: social
title: Social
about: A network of many servers, each with the same API.
home: https://social.example
docs: https://social.example/docs
areas: [web]
origin: ${access.server}
access:
  way: key
  fields:
    - { id: server, label: Server address, secret: false, format: origin }
    - { id: apiToken, label: Access token, secret: true, optional: true }
  send: { header: Authorization, as: \"Bearer ${apiToken}\" }
terms: { resale: unclear, source: https://social.example/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

const SOCIAL_READ: &str = "kind: tool
version: 1
id: social.page-read
does: page.text.read
title: Read a page of a server
about: Reads the text of a page on the server the workspace runs.
effect: read
input: { type: object, required: [url], properties: { url: { type: string } } }
request: { method: GET, path: /read, query: { url: \"${input.url}\" } }
answer: { form: json, job: { title: title, text: text } }
price: { per: free, source: https://social.example/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

#[tokio::test]
async fn a_server_a_person_names_is_checked_before_anything_reaches_it() {
    let server = server("own").await;
    let [acme, birch] = two_workspaces();
    let files = json!({ "providers/social/provider.yaml": SOCIAL, "providers/social/tools/page-read.yaml": SOCIAL_READ });
    let (status, service) = server.put_own(&acme, "social", files).await;
    assert_eq!(status, StatusCode::OK, "{service}");
    let input = json!({ "url": "https://social.example/about" });
    let (status, refused) = server.run(&acme, "social.page-read", input.clone()).await;
    assert_eq!(
        (status, &refused["code"], &refused["message"]),
        (
            StatusCode::CONFLICT,
            &json!("needs_connection"),
            &json!("Connect Social first.")
        ),
        "{refused}"
    );
    for (address, sentence) in [
        ("http://social.example", "must start with https://"),
        (
            "https://10.0.0.1",
            "must be a host name, not an address in numbers",
        ),
        ("https://nas.lan", "must be a public host name"),
    ] {
        let (status, refused) = server.connect(&acme, json!({ "server": address })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{address}: {refused}");
        let named = json!({ "path": "fields.server", "message": sentence });
        let errors = refused["errors"].as_array().expect("errors");
        assert!(errors.contains(&named), "{address}: {refused}");
    }
    let (status, refused) = server
        .connect(
            &acme,
            json!({ "server": "https://social.example", "apiToken": "made-up\ntoken" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert!(!refused.to_string().contains("made-up"), "{refused}");
    let (_, kept) = server.get(&acme, "/v1/toolbox/connections/social").await;
    assert_eq!(
        (&kept["connected"], &kept["canRun"]),
        (&json!(false), &json!(false)),
        "{kept}"
    );
    assert_eq!(
        server.runner.calls(),
        Vec::<String>::new(),
        "nothing reached the server"
    );

    let (status, connected) = server
        .connect(&acme, json!({ "server": "https://Social.Example/" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{connected}");
    assert_eq!(
        (&connected["connected"], &connected["canRun"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(
        connected["fields"][0]["value"],
        json!("https://social.example")
    );
    assert_eq!(connected["changedBy"], json!("operator"));
    let page = json!({ "title": "About", "text": "A server." });
    server.runner.run_answers(Ok(answer(found(page.clone()))));
    let (status, run) = server.run(&acme, "social.page-read", input.clone()).await;
    assert_eq!((status, &run["result"]), (StatusCode::OK, &page), "{run}");
    assert_eq!(
        server.runner.calls(),
        [r#"run social.page-read {"server":"https://social.example"}"#]
    );
    let (_, listed) = server.get(&acme, "/v1/toolbox/connections").await;
    assert_eq!(listed.as_array().map(Vec::len), Some(1), "{listed}");
    assert_eq!(
        server.get(&birch, "/v1/toolbox/connections").await.1,
        json!([])
    );

    let request = Request::delete("/v1/toolbox/connections/social")
        .body(Body::empty())
        .expect("a request");
    let (status, removed) = server.send(&operator_of(&acme), request).await;
    assert_eq!(
        (status, &removed["connected"]),
        (StatusCode::OK, &json!(false)),
        "{removed}"
    );
    let (status, _) = server.run(&acme, "social.page-read", input).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

/// A key made up for the tests of connections.
const KEY: &str = "made-up-token-4821";

#[derive(Default)]
struct Rows(Vec<Value>);

#[async_trait]
impl ExportSink for Rows {
    async fn row(&mut self, _: &TableName, row: Value) -> Result<(), PlanError> {
        self.0.push(row);
        Ok(())
    }
}

#[tokio::test]
async fn a_key_is_kept_sealed_no_read_shows_it_and_only_runs_of_its_service_get_it() {
    let server = server("own").await;
    let [acme, birch] = two_workspaces();
    let files = json!({ "providers/social/provider.yaml": SOCIAL, "providers/social/tools/page-read.yaml": SOCIAL_READ });
    let (status, service) = server.put_own(&acme, "social", files).await;
    assert_eq!(status, StatusCode::OK, "{service}");
    let fields = json!({ "server": "https://social.example", "apiToken": KEY });
    let (status, saved) = server.connect(&acme, fields).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let field = &saved["fields"][1];
    assert_eq!(
        (&field["id"], &field["value"], &field["kept"]),
        (&json!("apiToken"), &Value::Null, &json!(true)),
        "{saved}"
    );
    let left_out = json!({ "server": "https://social.example" });
    let (_, again) = server.connect(&acme, left_out).await;
    assert_eq!(
        again["fields"][1]["kept"],
        json!(true),
        "a key left out stays: {again}"
    );

    let page = json!({ "title": "About", "text": "A server." });
    server.runner.run_answers(Ok(answer(found(page.clone()))));
    let input = json!({ "url": "https://social.example/about" });
    let (status, run) = server.run(&acme, "social.page-read", input.clone()).await;
    assert_eq!(
        (status, &run["key"]),
        (StatusCode::OK, &json!("own")),
        "{run}"
    );
    let other = json!({ "title": "About Example", "text": "Example makes examples." });
    server.runner.run_answers(Ok(answer(found(other))));
    let elsewhere = json!({ "url": "https://example.com/about" });
    let (status, _) = server.run(&acme, "delta.page-read", elsewhere).await;
    assert_eq!(status, StatusCode::OK);
    let handed =
        format!(r#"run social.page-read {{"server":"https://social.example"}} apiToken={KEY}"#);
    assert_eq!(
        server.runner.calls(),
        [handed.clone(), "run delta.page-read".to_owned()],
        "only a run of its own service gets the key"
    );

    let (_, one) = server.get(&acme, "/v1/toolbox/connections/social").await;
    let (_, all) = server.get(&acme, "/v1/toolbox/connections").await;
    let (_, runs) = server.get(&acme, "/v1/toolbox/runs").await;
    let audit = format!("{:?}", server.host.audit());
    assert!(
        audit.contains("apiToken"),
        "the audit names the field: {audit}"
    );
    let plan = ToolboxModule.data_plan().expect("a plan");
    let cx = server.host.context(&ToolboxModule);
    let owner = server.database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let mut rows = Rows::default();
    plan.export(&cx, &txn, acme.id, &mut rows)
        .await
        .expect("rows");
    let exported = Value::Array(rows.0).to_string();
    assert!(exported.contains("https://social.example"), "{exported}");
    assert!(!exported.contains("sealed_keys"), "{exported}");
    let reads = [
        saved.to_string(),
        again.to_string(),
        run.to_string(),
        one.to_string(),
    ];
    let reads = reads
        .into_iter()
        .chain([all.to_string(), runs.to_string(), audit, exported]);
    for read in reads {
        assert!(!read.contains(KEY), "no read shows the key: {read}");
    }

    plan.relocate(&cx, &txn, acme.id, birch.id)
        .await
        .expect("moved");
    txn.commit().await.expect("kept");
    server.runner.run_answers(Ok(answer(found(page))));
    let (status, moved) = server.run(&birch, "social.page-read", input).await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(
        server.runner.calls().last(),
        Some(&handed),
        "the key moved with its workspace, sealed again"
    );
    let taken = json!({ "server": "https://social.example", "apiToken": null });
    let (status, taken) = server.connect(&birch, taken).await;
    assert_eq!(
        (status, &taken["fields"][1]["kept"]),
        (StatusCode::OK, &json!(false)),
        "{taken}"
    );
}

#[tokio::test]
async fn a_key_is_refused_where_the_operator_set_nothing_to_seal_it_with() {
    let server = serving("own", None).await;
    let [acme, _] = two_workspaces();
    let files = json!({ "providers/social/provider.yaml": SOCIAL, "providers/social/tools/page-read.yaml": SOCIAL_READ });
    let (status, service) = server.put_own(&acme, "social", files).await;
    assert_eq!(status, StatusCode::OK, "{service}");
    let fields = json!({ "server": "https://social.example", "apiToken": KEY });
    let (status, refused) = server.connect(&acme, fields).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::SERVICE_UNAVAILABLE, &json!("no_sealing_key")),
        "{refused}"
    );
    assert!(!refused.to_string().contains(KEY), "{refused}");
    let (_, kept) = server.get(&acme, "/v1/toolbox/connections/social").await;
    assert_eq!(kept["connected"], json!(false), "nothing was kept: {kept}");
}

/// The account of a person at the made-up network: the call its catalog entry names to prove a connection.
const SOCIAL_ACCOUNT: &str = "kind: tool
version: 1
id: social.account
title: Read the account
about: Shows the name of the account the token belongs to.
effect: read
input: { type: object, properties: {} }
gives: one
output: { type: object, properties: { name: { type: string } } }
request: { method: GET, path: /account }
answer: { form: json, job: { name: name } }
price: { per: call, amount: 1, unit: call, usd: 0.01, source: https://social.example/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

impl Server {
    async fn check(&self, workspace: &Workspace, service: &str) -> (StatusCode, Value) {
        let request = Request::post(format!("/v1/toolbox/connections/{service}/check"))
            .body(Body::empty())
            .expect("a request");
        self.send(&operator_of(workspace), request).await
    }
}

#[tokio::test]
async fn a_check_asks_the_service_once_with_the_saved_connection_within_the_budgets() {
    let server = server("own").await;
    let [acme, birch] = two_workspaces();
    let probed = SOCIAL.replace("terms:", "probe: { tool: social.account }\nterms:");
    let files = json!({
        "providers/social/provider.yaml": probed,
        "providers/social/tools/page-read.yaml": SOCIAL_READ,
        "providers/social/tools/account.yaml": SOCIAL_ACCOUNT,
    });
    let (status, service) = server.put_own(&acme, "social", files).await;
    assert_eq!(status, StatusCode::OK, "{service}");
    let (status, refused) = server.check(&acme, "social").await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::CONFLICT, &json!("needs_connection")),
        "a check needs what a run needs: {refused}"
    );
    let fields = json!({ "server": "https://social.example", "apiToken": KEY });
    let (status, saved) = server.connect(&acme, fields).await;
    assert_eq!(status, StatusCode::OK, "{saved}");

    server.put_budget(&acme, json!({ "dayUsd": 0.005 })).await;
    let (status, over) = server.check(&acme, "social").await;
    assert_eq!(
        (status, &over["code"]),
        (StatusCode::CONFLICT, &json!("over_budget")),
        "the check costs what the catalog says: {over}"
    );
    assert_eq!(server.runner.calls(), Vec::<String>::new());
    server.put_budget(&acme, json!({})).await;

    let account = json!({ "name": "Acme" });
    server.runner.run_answers(Ok(paid(found(account))));
    let (status, works) = server.check(&acme, "social").await;
    assert_eq!(status, StatusCode::OK, "{works}");
    let seen = (
        &works["checked"],
        &works["ok"],
        &works["message"],
        &works["tool"],
    );
    let said = json!("Social answered with this connection.");
    assert_eq!(
        seen,
        (&json!(true), &json!(true), &said, &json!("social.account"))
    );
    let run = &works["run"];
    assert_eq!(
        (&run["tool"], &run["key"], &run["costUsd"]),
        (&json!("social.account"), &json!("own"), &json!(0.01)),
        "{works}"
    );
    let handed =
        format!(r#"run social.account {{"server":"https://social.example"}} apiToken={KEY}"#);
    assert_eq!(server.runner.calls(), [handed], "asked once");
    assert!(!works.to_string().contains(KEY), "{works}");

    let refused = CallError::permanent(KEY_REFUSED, "the service answered 401");
    server.runner.run_answers(Err(refused));
    let (status, fails) = server.check(&acme, "social").await;
    assert_eq!(status, StatusCode::OK, "{fails}");
    let seen = (&fails["checked"], &fails["ok"], &fails["message"]);
    let said = json!("The service refused the key.");
    assert_eq!(seen, (&json!(true), &json!(false), &said), "{fails}");
    let (_, runs) = server.get(&acme, "/v1/toolbox/runs").await;
    assert_eq!(
        runs.as_array().map(Vec::len),
        Some(2),
        "both are in the history"
    );
    let (_, budget) = server.get(&acme, "/v1/toolbox/budget").await;
    assert_eq!(
        budget["spentTodayUsd"],
        json!(0.01),
        "a refused key costs nothing"
    );
    let (status, theirs) = server.check(&birch, "social").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{theirs}");

    // A second service, as the library of a workspace is kept by when its services last changed.
    let quiet = SOCIAL
        .replace("id: social", "id: quiet")
        .replace("title: Social", "title: Quiet");
    let quiet = json!({
        "providers/quiet/provider.yaml": quiet,
        "providers/quiet/tools/page-read.yaml": SOCIAL_READ.replace("social.page-read", "quiet.page-read"),
    });
    let (status, added) = server.put_own(&acme, "quiet", quiet).await;
    assert_eq!(status, StatusCode::OK, "{added}");
    let (status, unchecked) = server.check(&acme, "quiet").await;
    assert_eq!(status, StatusCode::OK, "{unchecked}");
    let said = json!(
        "The catalog names no call to check Quiet with, so it was not asked. Run one of its tools to try the connection."
    );
    let seen = (
        &unchecked["checked"],
        &unchecked["ok"],
        &unchecked["message"],
        &unchecked["run"],
    );
    assert_eq!(seen, (&json!(false), &json!(false), &said, &Value::Null));
    assert_eq!(server.runner.calls().len(), 2, "nothing more was asked");
}
