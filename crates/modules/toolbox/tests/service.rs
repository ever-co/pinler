// SPDX-License-Identifier: Apache-2.0
//! The module serves `toolbox.jobs@1` as the suite of the contract asks, directly and over JSON.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops where it fails"
)]

use std::borrow::Cow;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use ever_pinler_catalog_api::Cost;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Contract};
use ever_pinler_core::env::Env;
use ever_pinler_core::id::{ContactId, JobId, PersonId, WorkspaceId};
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_events::Event;
use ever_pinler_mod_toolbox::ToolboxModule;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Erasing, Module as _, OnePerson, Personal};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, call_in, operator_of, two_workspaces};
use ever_pinler_tool_runner_api::{
    Found, Outcome, PollRequest, Priced, RunAnswer, RunRequest, TOO_MANY_REQUESTS, ToolRunner,
};
use ever_pinler_toolbox_api::testing::conformance::{self, Bench, Unanswered};
use ever_pinler_toolbox_api::testing::{MadeUpAnswer, MadeUpJob, MadeUpTool, jobs, start_of};
use ever_pinler_toolbox_api::{
    AskPrice, JobRun, ReadRuns, RunFinished, RunState, StartRun, ToolboxJobs,
};
use serde_json::{Map, Value, json};
use tempfile::TempDir;
use tokio::task::JoinSet;

/// The day somebody read the documentation of the made-up services.
const CHECKED: &str = "2026-12-20";

/// Runs the tools of the made-up jobs. One it does not know gets no answer.
struct MadeUpRunner {
    jobs: Vec<MadeUpJob>,
    calls: Mutex<Vec<WorkspaceId>>,
    /// Whether a call gets no answer, as when the server goes away during one.
    hangs: AtomicBool,
    /// What the next question about work gets.
    instead: Mutex<Option<Answer<RunAnswer>>>,
}

impl MadeUpRunner {
    fn tool(&self, request: &RunRequest) -> Option<&MadeUpTool> {
        let tools = self.jobs.iter().filter_map(|job| job.tool.as_ref());
        let mut tools = tools.filter(|tool| tool.id == request.tool.id);
        tools.next()
    }

    fn answer(&self, request: &RunRequest) -> Answer<RunAnswer> {
        match self.tool(request).map(|tool| &tool.answer) {
            Some(MadeUpAnswer::Found { result, cost_usd }) => {
                let found = Found {
                    job: Some(result.clone()),
                    rows: None,
                    total: None,
                    next: None,
                    raw: None,
                };
                Ok(answer(Outcome::Found(found), *cost_usd))
            }
            Some(MadeUpAnswer::Nothing) => Ok(answer(Outcome::Nothing, None)),
            Some(MadeUpAnswer::Failed { code, message }) => Err(CallError {
                code: Cow::Owned(code.clone()),
                ..CallError::permanent("refused", message)
            }),
            Some(MadeUpAnswer::Lost) | None => Err(CallError::outcome_unknown("no answer came")),
        }
    }
}

const fn answer(outcome: Outcome, usd: Option<f64>) -> RunAnswer {
    RunAnswer {
        outcome,
        cost: Cost {
            usd,
            amounts: Vec::new(),
            own: Vec::new(),
        },
        calls: 1,
    }
}

#[async_trait]
impl ToolRunner for MadeUpRunner {
    async fn price(&self, _: &Call, request: RunRequest) -> Answer<Priced> {
        let tool = self.tool(&request);
        Ok(Priced {
            most: Cost {
                usd: tool.and_then(|tool| tool.most_usd),
                ..Cost::unknown()
            },
            waits: tool.is_some_and(|tool| tool.waits),
            longest_seconds: 30,
        })
    }

    async fn run(&self, call: &Call, request: RunRequest) -> Answer<RunAnswer> {
        let workspace = call.workspace.as_ref().expect("the workspace");
        self.calls.lock().expect("the list").push(workspace.id);
        if self.hangs.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        if self.tool(&request).is_some_and(|tool| tool.waits) {
            let work = Outcome::Working {
                work: request.tool.id,
                pause_seconds: 5,
            };
            return Ok(answer(work, None));
        }
        self.answer(&request)
    }

    async fn poll(&self, _: &Call, request: PollRequest) -> Answer<RunAnswer> {
        let instead = self.instead.lock().expect("the answer").take();
        instead.unwrap_or_else(|| self.answer(&request.run))
    }
}

/// Writes a catalog with the made-up jobs, their services and their tools.
fn write_catalog(folder: &Path, jobs: &[MadeUpJob]) {
    let all: Vec<Value> = jobs.iter().map(|one| json!(one.job)).collect();
    let file = json!({
        "kind": "jobs", "version": 1, "area": "made-up", "title": "Made-up jobs",
        "about": "Jobs nobody does outside of a test.", "jobs": all,
    });
    write(&folder.join("jobs/made-up.yaml"), &file);
    for made_up in jobs {
        let Some(tool) = &made_up.tool else {
            continue;
        };
        let (service, name) = tool.id.split_once('.').expect("a service and a name");
        let service = folder.join("providers").join(service);
        write(&service.join("provider.yaml"), &service_of(tool));
        let path = service.join("tools").join(format!("{name}.yaml"));
        write(&path, &tool_of(made_up, tool));
    }
}

fn service_of(tool: &MadeUpTool) -> Value {
    let home = format!("https://{}", tool.host);
    json!({
        "kind": "provider", "version": 1, "id": tool.id.split('.').next(),
        "title": tool.service, "about": "A made-up service.",
        "home": home, "docs": home, "origin": home,
        "areas": ["made-up"], "access": { "way": "none" },
        "terms": { "resale": "allowed", "source": home, "checked": CHECKED },
        "checked": CHECKED,
    })
}

fn tool_of(made_up: &MadeUpJob, tool: &MadeUpTool) -> Value {
    let price = tool.most_usd.map_or_else(
        || json!({ "per": "call", "amount": 1, "unit": "credit" }),
        |usd| json!({ "per": "call", "amount": 1, "unit": "credit", "usd": usd }),
    );
    json!({
        "kind": "tool", "version": 1, "id": tool.id, "does": made_up.job.id,
        "title": made_up.job.title, "about": made_up.job.about, "effect": "read",
        "personal": made_up.job.personal, "input": made_up.job.input,
        "request": { "method": "GET", "path": "/" }, "answer": { "job": {} },
        "price": price, "checked": CHECKED,
    })
}

fn write(path: &Path, content: &Value) {
    let folder = path.parent().expect("a folder");
    fs::create_dir_all(folder).expect("the folder");
    fs::write(path, content.to_string()).expect("the file");
}

/// Which jobs somebody took, and how many of them are not done yet.
#[derive(Default)]
struct Taken {
    jobs: Vec<JobId>,
    going: usize,
}

/// Does the queued calls of runs while the module waits for them, as the worker of a server does beside it.
async fn work(host: Arc<TestHost>, taken: Arc<Mutex<Taken>>) {
    loop {
        for job in host.jobs() {
            if job.kind.to_string() == "run-tool" {
                do_once(&host, &taken, &job).await;
            }
            tokio::task::yield_now().await;
        }
        tokio::time::sleep(LOOK).await;
    }
}

/// Longer than any run is kept.
const LONGER_THAN_KEPT: time::Duration = time::Duration::days(100);

/// How often the worker and a test look for something new.
const LOOK: Duration = Duration::from_millis(5);

/// Does a job, unless somebody took it before.
async fn do_once(host: &TestHost, taken: &Mutex<Taken>, job: &ever_pinler_jobs::Job) {
    {
        let mut taken = taken.lock().expect("the jobs");
        if taken.jobs.contains(&job.id) {
            return;
        }
        taken.jobs.push(job.id);
        taken.going += 1;
    }
    do_job(host, job).await;
    taken.lock().expect("the jobs").going -= 1;
}

async fn do_job(host: &TestHost, job: &ever_pinler_jobs::Job) {
    let cx = host.context(&ToolboxModule);
    let mut declared = ToolboxModule.jobs().into_iter();
    let declared = declared.find(|one| one.kind == job.kind);
    let handler = declared.expect("a declared kind").handler;
    handler.run(&cx, job).await.expect("done");
}

/// The module over a database of its own, with the made-up services.
struct ModuleBench {
    host: Arc<TestHost>,
    runner: Arc<MadeUpRunner>,
    served: Arc<dyn ToolboxJobs>,
    projects: AtomicU64,
    taken: Arc<Mutex<Taken>>,
    /// Ends with the bench.
    workers: JoinSet<()>,
    _database: TestDatabase,
    _catalog: Option<TempDir>,
}

impl ModuleBench {
    async fn with_made_up_jobs() -> Self {
        let folder = tempfile::tempdir().expect("a folder");
        let jobs = jobs();
        write_catalog(folder.path(), &jobs);
        let place = folder.path().display().to_string();
        let bench = Self::over(place, jobs).await;
        Self {
            _catalog: Some(folder),
            ..bench
        }
    }

    /// With a worker beside it, as every server has one.
    fn at_work(mut self) -> Self {
        let work = work(self.host.clone(), self.taken.clone());
        self.workers.spawn(work);
        self
    }

    async fn over(catalog: String, jobs: Vec<MadeUpJob>) -> Self {
        let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
        let values = HashMap::from([("PINLER_CATALOG".to_owned(), catalog)]);
        let env = Env::from_source(values).declared(&ToolboxModule.manifest().env);
        let runner = Arc::new(MadeUpRunner {
            jobs,
            calls: Mutex::default(),
            hangs: AtomicBool::default(),
            instead: Mutex::default(),
        });
        let host = TestHost::new(database.app().await)
            .env(env.expect("the setting"))
            .offer::<dyn ToolRunner>(runner.clone());
        Self {
            served: host.service::<dyn ToolboxJobs>(&ToolboxModule),
            host: Arc::new(host),
            runner,
            projects: AtomicU64::new(0x9A0_0000),
            taken: Arc::default(),
            workers: JoinSet::new(),
            _database: database,
            _catalog: None,
        }
    }

    /// The module as another process calls it.
    fn over_json(self) -> Self {
        let served = <dyn ToolboxJobs as Contract>::remote(
            <dyn ToolboxJobs as Contract>::endpoint(self.served.clone()),
        );
        Self { served, ..self }
    }

    /// The module called directly, and the module called over JSON.
    async fn both() -> [Self; 2] {
        let direct = Self::with_made_up_jobs().await.at_work();
        let remote = Self::with_made_up_jobs().await.at_work();
        [direct, remote.over_json()]
    }

    async fn send(&self, workspace: &Workspace, request: Request<Body>) -> (StatusCode, Value) {
        let caller = operator_of(workspace);
        let answer = self.host.send(&ToolboxModule, Some(&caller), request).await;
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 1_000_000).await;
        let body = body.expect("a body");
        (status, serde_json::from_slice(&body).expect("json"))
    }

    async fn get(&self, workspace: &Workspace, path: &str) -> (StatusCode, Value) {
        let request = Request::get(path).body(Body::empty()).expect("a request");
        self.send(workspace, request).await
    }

    async fn put(&self, workspace: &Workspace, path: &str, body: &Value) {
        let request = Request::put(path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .expect("a request");
        let (status, answer) = self.send(workspace, request).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }

    /// The next job of a workspace that makes a call or asks about long work, which nobody took yet, and whether one that
    /// somebody took goes on.
    fn next_job(&self, workspace: &Workspace) -> (Option<ever_pinler_jobs::Job>, bool) {
        let taken = self.taken.lock().expect("the jobs");
        let mut jobs = self.host.jobs().into_iter();
        let next = jobs.find(|job| {
            let kind = job.kind.to_string();
            let is_work = kind == "run-tool" || kind == "ask-about-work";
            is_work && job.workspace == Some(workspace.id) && !taken.jobs.contains(&job.id)
        });
        (next, taken.going > 0)
    }

    /// Asks a service once about the work of a workspace, and gives this for its answer.
    async fn poll_once(&self, workspace: &Workspace, gets: Answer<RunAnswer>) {
        *self.runner.instead.lock().expect("the answer") = Some(gets);
        let waits = async {
            loop {
                match self.next_job(workspace) {
                    (Some(question), false) => return question,
                    _ => tokio::time::sleep(LOOK).await,
                }
            }
        };
        let question = tokio::time::timeout(Duration::from_secs(20), waits).await;
        let question = question.expect("one question about the work waits");
        assert_eq!(question.kind.to_string(), "ask-about-work");
        do_once(&self.host, &self.taken, &question).await;
        let left = self.runner.instead.lock().expect("the answer").take();
        assert!(left.is_none(), "the service was asked");
    }

    /// The run of this start, as the module that asked reads it by its key.
    async fn run_of(&self, workspace: &Workspace, start: &StartRun) -> JobRun {
        let ask = ReadRuns {
            project: start.project,
            ids: Vec::new(),
            keys: vec![start.key.clone()],
        };
        let runs = self.served.read(&call_in(workspace), ask).await;
        let mut runs = runs.expect("an answer").into_iter();
        runs.next().expect("the run")
    }
}

#[async_trait]
impl Bench for ModuleBench {
    fn toolbox(&self) -> Arc<dyn ToolboxJobs> {
        self.served.clone()
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        let count = self.projects.fetch_add(1, Ordering::Relaxed);
        ProjectId(CountedIds::nth(count))
    }

    fn actor(&self) -> Actor {
        Actor::Person(PersonId(CountedIds::nth(1)))
    }

    async fn set_people_search(&self, workspace: &Workspace, purpose: Option<&str>) {
        let body = json!({ "on": purpose.is_some(), "purpose": purpose });
        self.put(workspace, "/v1/toolbox/people-search", &body)
            .await;
    }

    async fn set_budget(&self, workspace: &Workspace, month_usd: f64) {
        let body = json!({ "monthUsd": month_usd });
        self.put(workspace, "/v1/toolbox/budget", &body).await;
    }

    async fn finish(&self, workspace: &Workspace) {
        loop {
            match self.next_job(workspace) {
                (Some(job), _) => do_once(&self.host, &self.taken, &job).await,
                (None, true) => tokio::time::sleep(LOOK).await,
                (None, false) => return,
            }
        }
    }

    async fn ask_in_vain(&self, workspace: &Workspace, gets: Unanswered) {
        let error = match gets {
            Unanswered::TooMany => CallError::permanent(TOO_MANY_REQUESTS, "status 429").wait(20),
            Unanswered::Lost => CallError::outcome_unknown("no answer came"),
        };
        self.poll_once(workspace, Err(error)).await;
    }

    async fn run_out_of_time(&self, workspace: &Workspace) {
        self.host.clock().advance(time::Duration::HOUR);
        let work = Outcome::Working {
            work: "the work".to_owned(),
            pause_seconds: 5,
        };
        self.poll_once(workspace, Ok(answer(work, None))).await;
    }

    async fn time_is_over(&self, workspace: &Workspace) {
        let mut jobs = self.host.jobs().into_iter();
        let erases = jobs.find(|job| {
            job.kind.to_string() == "erase-runs" && job.workspace == Some(workspace.id)
        });
        let Some(erases) = erases else {
            return;
        };
        self.host.clock().advance(LONGER_THAN_KEPT);
        do_job(&self.host, &erases).await;
        self.host.clock().advance(-LONGER_THAN_KEPT);
    }

    async fn erase_person(&self, workspace: &Workspace, person: &RecordRef) {
        let cx = self.host.context(&ToolboxModule);
        let plan = ToolboxModule.data_plan().expect("a plan");
        let Personal::Held(plan) = plan.personal() else {
            panic!("the runs hold something about people");
        };
        let person = OnePerson {
            ids: vec![ContactId(person.id)],
            project: None,
            before: None,
        };
        let scope = TenantScope::for_workspace(workspace.id);
        loop {
            let txn = cx.txn(&scope).await.expect("a transaction");
            // A run that goes on refuses, and the host asks again later. What was done until then stays.
            let Ok(Erasing::More) = plan.erase_person(&cx, &txn, &person).await else {
                return;
            };
            txn.commit().await.expect("kept");
        }
    }

    async fn calls(&self, workspace: &Workspace) -> u32 {
        let calls = self.runner.calls.lock().expect("the list");
        let calls = calls.iter().filter(|called| **called == workspace.id);
        u32::try_from(calls.count()).expect("few calls")
    }

    async fn finished(&self, workspace: &Workspace) -> Vec<RunFinished> {
        let events = self.host.events().into_iter();
        let ours = events.filter(|event| {
            event.workspace == Some(workspace.id) && event.event_type == RunFinished::TYPE
        });
        ours.map(|event| serde_json::from_value(event.data).expect("the event"))
            .collect()
    }
}

#[tokio::test]
async fn a_price_is_the_most_a_job_can_cost() {
    for bench in ModuleBench::both().await {
        conformance::pricing(&bench).await;
    }
}

#[tokio::test]
async fn a_field_that_is_left_out_is_in_no_answer() {
    for bench in ModuleBench::both().await {
        conformance::leaving_out(&bench).await;
    }
}

#[tokio::test]
async fn what_cannot_run_says_why_and_leaves_its_key_free() {
    for bench in ModuleBench::both().await {
        conformance::refusing(&bench).await;
    }
}

#[tokio::test]
async fn a_run_says_what_came_of_it() {
    for bench in ModuleBench::both().await {
        conformance::running(&bench).await;
    }
}

#[tokio::test]
async fn twenty_starts_with_one_key_are_one_run() {
    for bench in ModuleBench::both().await {
        conformance::repeating(&bench).await;
    }
}

#[tokio::test]
async fn long_work_answers_at_once_and_ends_once() {
    for bench in ModuleBench::both().await {
        conformance::waiting(&bench).await;
    }
}

#[tokio::test]
async fn nothing_asks_again_after_a_lost_answer() {
    for bench in ModuleBench::both().await {
        conformance::losing(&bench).await;
    }
}

#[tokio::test]
async fn a_question_without_an_answer_does_not_end_long_work() {
    for bench in ModuleBench::both().await {
        conformance::asking_about_work(&bench).await;
    }
}

#[tokio::test]
async fn long_work_out_of_time_may_be_paid_for() {
    for bench in ModuleBench::both().await {
        conformance::running_out_of_time(&bench).await;
    }
}

#[tokio::test]
async fn a_run_is_read_in_its_own_project() {
    for bench in ModuleBench::both().await {
        conformance::reading(&bench).await;
    }
}

#[tokio::test]
async fn people_are_looked_for_only_with_a_purpose() {
    for bench in ModuleBench::both().await {
        conformance::looking_for_people(&bench).await;
    }
}

#[tokio::test]
async fn a_run_whose_time_is_over_keeps_its_key_and_its_cost() {
    for bench in ModuleBench::both().await {
        conformance::erasing(&bench).await;
    }
}

#[tokio::test]
async fn what_was_asked_and_found_for_a_person_goes_with_them() {
    for bench in ModuleBench::both().await {
        conformance::erasing_a_person(&bench).await;
    }
}

#[tokio::test]
async fn no_run_starts_that_could_pass_the_budget() {
    for bench in ModuleBench::both().await {
        conformance::budgeting(&bench).await;
    }
}

#[tokio::test]
async fn the_page_leaves_a_run_of_a_project_to_the_module_that_asked_for_it() {
    let bench = ModuleBench::with_made_up_jobs().await.at_work();
    let [acme, _] = two_workspaces();
    let run = bench
        .served
        .run(&call_in(&acme), start_of("company.find", 1))
        .await;
    let run = run.expect("an answer").expect("a run");
    let (status, runs) = bench.get(&acme, "/v1/toolbox/runs").await;
    assert_eq!((status, runs), (StatusCode::OK, json!([])));
    for path in ["", "/file?format=json"] {
        let path = format!("/v1/toolbox/runs/{}{path}", run.id);
        let (status, _) = bench.get(&acme, &path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    let (_, budget) = bench.get(&acme, "/v1/toolbox/budget").await;
    assert_eq!(
        budget["spentTodayUsd"],
        json!(0.02),
        "it counts all the same"
    );
}

#[tokio::test]
async fn no_other_tool_is_asked_after_a_lost_answer() {
    let catalog = format!("{}/tests/catalog", env!("CARGO_MANIFEST_DIR"));
    let bench = ModuleBench::over(catalog, Vec::new()).await.at_work();
    let [acme, _] = two_workspaces();
    let mut input = Map::new();
    input.insert("url".to_owned(), "https://example.com/".into());
    let start = StartRun {
        job: "page.text.read".to_owned(),
        input: input.clone(),
        ..start_of("company.find", 1)
    };
    let run = bench.served.run(&call_in(&acme), start).await;
    let run = run.expect("an answer").expect("a run");
    assert_eq!(run.state, RunState::Failed);
    assert_eq!(bench.calls(&acme).await, 1, "the second tool is not asked");

    let request = Request::post("/v1/toolbox/jobs/page.text.read/runs")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "input": input }).to_string()))
        .expect("a request");
    let (_, run) = bench.send(&acme, request).await;
    assert_eq!(run["state"], json!("failed"), "{run}");
    assert_eq!(bench.calls(&acme).await, 2, "nor for a person");
}

#[tokio::test]
async fn the_demo_calls_no_service_for_a_module() {
    let bench = ModuleBench::with_made_up_jobs().await.at_work();
    let cx = bench.host.context(&ToolboxModule);
    let name = WorkspaceName::from_static("the-demo");
    let demo = cx.workspaces().ensure(&name, WorkspaceKind::Demo).await;
    let demo = demo.expect("the demo");
    let start = start_of("company.find", 1);
    let ask = AskPrice {
        project: start.project,
        job: start.job.clone(),
        input: start.input.clone(),
    };
    let run = bench.served.run(&call_in(&demo), start).await;
    let refused = run.expect("an answer").expect_err("no run");
    let sentence =
        "The demo does not call outside services. Open your own workspace to run a tool.";
    assert_eq!(
        (
            refused.status,
            refused.code.as_ref(),
            refused.message.as_str()
        ),
        (403, "DEMO_UNAVAILABLE", sentence)
    );
    assert_eq!(bench.calls(&demo).await, 0);
    let price = bench.served.price(&call_in(&demo), ask).await;
    assert!(price.expect("an answer").is_ok(), "a price calls nobody");
}

#[tokio::test]
async fn a_run_goes_on_when_the_module_that_asked_went_away() {
    let bench = ModuleBench::with_made_up_jobs().await;
    let [acme, _] = two_workspaces();
    let start = start_of("company.find", 1);
    bench.runner.hangs.store(true, Ordering::SeqCst);
    let call = call_in(&acme);
    let asked = bench.served.run(&call, start.clone());
    let left = tokio::time::timeout(Duration::from_millis(700), asked).await;
    assert!(left.is_err(), "the caller left before the run ended");
    bench.runner.hangs.store(false, Ordering::SeqCst);
    bench.finish(&acme).await;
    let run = bench.run_of(&acme, &start).await;
    assert_eq!(run.state, RunState::Found, "{run:?}");
    assert_eq!(bench.calls(&acme).await, 1, "paid once");
}

#[tokio::test]
async fn a_caller_with_little_time_gets_the_run_as_it_is_then() {
    let bench = ModuleBench::with_made_up_jobs().await;
    let [acme, _] = two_workspaces();
    let start = start_of("company.find", 1);
    let mut call = call_in(&acme);
    call.deadline = TEST_NOW + time::Duration::seconds(2);
    let run = bench.served.run(&call, start.clone()).await;
    let run = run.expect("an answer").expect("a run");
    let given = (run.state, run.key.as_str(), run.finished_at);
    assert_eq!(given, (RunState::Working, start.key.as_str(), None));
    bench.finish(&acme).await;
    let ended = bench.run_of(&acme, &start).await;
    assert_eq!((ended.id, ended.state), (run.id, RunState::Found));
}
