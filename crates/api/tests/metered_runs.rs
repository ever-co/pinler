// SPDX-License-Identifier: Apache-2.0
//! The limit an operator sets for metered runs, with the module that starts them and the module that counts them, over
//! one database. A limit that is set is kept, or the server does not start.
#![cfg(all(feature = "projects", feature = "research", feature = "usage"))]
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use ever_pinler_api::compose;
use ever_pinler_core::async_trait;
use ever_pinler_core::env::Env;
use ever_pinler_core::name::PartId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::TenantTxn;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_mod_research::ResearchModule;
use ever_pinler_mod_usage::UsageModule;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Module, PartRefusal, PartView, Parts, Unavailable};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_host::{Installation, Refusal};
use ever_pinler_plugin_research_fake::ResearchFake;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_research_provider_api::ResearchProvider;
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use ever_pinler_usage_api::Usage;
use serde_json::{Map, Value, json};
use uuid::Uuid;

const LIMITS: &str = "PINLER_METERED_RUN_LIMITS";
/// The project of the first workspace. The one of the second is next to it.
const PROJECT: u128 = 0x5173;
/// The part the test host offers its services as.
const OFFERED: PartId = PartId::from_static("offered-by-the-test");
const LIMIT_REACHED: &str =
    "The tenant monthly metered-run limit has been reached. No provider call was made.";

/// The made-up supplier, on and set up, in every workspace.
struct OneSupplier(PartView);

#[async_trait]
impl Parts for OneSupplier {
    async fn list(&self, _: &TenantScope) -> Result<Vec<PartView>, Unavailable> {
        Ok(vec![self.0.clone()])
    }

    async fn switch(&self, _: &TenantTxn, _: &PartId, _: bool) -> Result<(), PartRefusal> {
        Err(PartRefusal::Unknown)
    }

    async fn set(
        &self,
        _: &TenantTxn,
        _: &PartId,
        _: Map<String, Value>,
    ) -> Result<(), PartRefusal> {
        Err(PartRefusal::Unknown)
    }

    async fn save_account(
        &self,
        _: &TenantTxn,
        _: &PartId,
        _: BTreeMap<String, Option<Secret>>,
    ) -> Result<(), PartRefusal> {
        Err(PartRefusal::Unknown)
    }

    async fn remove_account(&self, _: &TenantTxn, _: &PartId) -> Result<(), PartRefusal> {
        Err(PartRefusal::Unknown)
    }
}

fn supplier_of(fake: &ResearchFake) -> OneSupplier {
    let mut manifest = fake.manifest();
    manifest.id = OFFERED;
    OneSupplier(PartView {
        manifest: Arc::new(manifest),
        on: true,
        lock: None,
        configured: true,
        settings: Map::new(),
        takes_account: false,
        account: None,
        more_accounts: Vec::new(),
        lacks: None,
        uses_operators_account: false,
    })
}

fn project_of(workspace: &Workspace) -> Uuid {
    let [first, _] = two_workspaces();
    Uuid::from_u128(PROJECT + u128::from(workspace.id != first.id))
}

fn projects() -> FakeProjects {
    let projects = FakeProjects::new(Arc::new(FakeIdentity::new()));
    for workspace in two_workspaces() {
        projects.add(Project {
            id: ProjectId::from(project_of(&workspace)),
            workspace_id: workspace.id,
            name: "Example".to_owned(),
            domain: "example.com".to_owned(),
            market: "US".to_owned(),
            language: "en".to_owned(),
            created_at: TEST_NOW,
        });
    }
    projects
}

/// The two modules as one server has them: research asks the module of usage itself.
struct Server {
    _database: TestDatabase,
    usage: TestHost,
    research: TestHost,
}

async fn server(limits: &str) -> Server {
    let tables = [ResearchModule.migrations(), UsageModule.migrations()];
    let database = TestDatabase::migrated(tables.into_iter().flatten()).await;
    let values = HashMap::from([(LIMITS.to_owned(), limits.to_owned())]);
    let limits = Env::from_source(values).declared(&UsageModule.manifest().env);
    let usage = TestHost::new(database.app().await).env(limits.expect("the limits"));
    let fake = ResearchFake::built_in("metered-sample").expect("the made-up supplier");
    let research = TestHost::new(database.app().await)
        .offer::<dyn Projects>(Arc::new(projects()))
        .offer::<dyn ResearchProvider>(fake.provider())
        .offer::<dyn Usage>(usage.service::<dyn Usage>(&UsageModule))
        .parts(Arc::new(supplier_of(&fake)));
    Server {
        _database: database,
        usage,
        research,
    }
}

async fn ask(
    host: &TestHost,
    module: &dyn Module,
    workspace: &Workspace,
    (method, path): (Method, &str),
    body: Option<Value>,
) -> (StatusCode, Value) {
    let request = Request::builder().method(method).uri(path);
    let request = request.header(header::CONTENT_TYPE, "application/json");
    let body = body.map_or_else(Body::empty, |body| Body::from(body.to_string()));
    let caller = operator_of(workspace);
    let request = request.body(body).expect("a request");
    let answer = host.send(module, Some(&caller), request).await;
    let status = answer.status();
    let body = to_bytes(answer.into_body(), 100_000).await.expect("a body");
    (status, serde_json::from_slice(&body).expect("JSON"))
}

impl Server {
    /// Starts a run of so many units, and answers its address.
    async fn start(&self, workspace: &Workspace, samples: u64) -> String {
        let runs = format!("/v1/projects/{}/runs", project_of(workspace));
        let body = json!({ "providerId": "metered-sample", "capability": "measure", "input": { "samples": samples, "term": "espresso" } });
        let asked = (Method::POST, runs.as_str());
        let started = ask(
            &self.research,
            &ResearchModule,
            workspace,
            asked,
            Some(body),
        )
        .await;
        assert_eq!(started.0, StatusCode::ACCEPTED, "{}", started.1);
        format!("{runs}/{}", started.1["id"].as_str().expect("an id"))
    }

    /// Runs the job of a run, as the worker does.
    async fn collect(&self, run: &str) {
        let id = run
            .rsplit('/')
            .next()
            .and_then(|id| Uuid::parse_str(id).ok());
        let jobs = self.research.jobs();
        let job = jobs.iter().find(|job| job.record == id);
        let job = job.expect("the job of the run");
        let declared = ResearchModule.jobs();
        let of_kind = declared.iter().find(|one| one.kind == job.kind);
        let cx = self.research.context(&ResearchModule);
        let done = of_kind.expect("its handler").handler.run(&cx, job).await;
        done.expect("the run ends");
    }

    /// How a run ended: its status, and why it failed.
    async fn end_of(&self, workspace: &Workspace, run: &str) -> (Value, Value) {
        let asked = (Method::GET, run);
        let (_, run) = ask(&self.research, &ResearchModule, workspace, asked, None).await;
        (run["status"].clone(), run["error"].clone())
    }

    async fn month(&self, workspace: &Workspace) -> Value {
        let asked = (Method::GET, "/v1/usage");
        let (_, month) = ask(&self.usage, &UsageModule, workspace, asked, None).await;
        json!([
            month["meteredRuns"],
            month["reservedUnits"],
            month["limit"],
            month["remaining"]
        ])
    }
}

#[tokio::test]
async fn a_run_past_the_limit_ends_without_a_call_and_one_that_fits_still_runs() {
    let server = server(r#"{"acme":3,"*":100}"#).await;
    let [acme, birch] = two_workspaces();
    let mut ends = Vec::new();
    for samples in [2, 2, 1] {
        let run = server.start(&acme, samples).await;
        server.collect(&run).await;
        ends.push(server.end_of(&acme, &run).await);
    }
    let completed = (json!("completed"), Value::Null);
    let refused = (json!("failed"), json!(LIMIT_REACHED));
    assert_eq!(ends, [completed.clone(), refused, completed.clone()]);
    assert_eq!(server.month(&acme).await, json!([2, 3, 3, 0]));

    let run = server.start(&birch, 5).await;
    server.collect(&run).await;
    assert_eq!(server.end_of(&birch, &run).await, completed);
    assert_eq!(server.month(&birch).await, json!([1, 5, 100, 95]));
}

#[tokio::test]
async fn runs_collected_together_never_pass_the_limit_between_them() {
    let server = server(r#"{"*":2}"#).await;
    let [acme, _] = two_workspaces();
    let mut runs = Vec::new();
    for _ in 0..4 {
        runs.push(server.start(&acme, 1).await);
    }
    tokio::join!(
        server.collect(&runs[0]),
        server.collect(&runs[1]),
        server.collect(&runs[2]),
        server.collect(&runs[3]),
    );
    let mut completed = 0;
    for run in &runs {
        let (status, error) = server.end_of(&acme, run).await;
        if status == "completed" {
            completed += 1;
        } else {
            assert_eq!(error, LIMIT_REACHED);
        }
    }
    assert_eq!(completed, 2);
    assert_eq!(server.month(&acme).await, json!([2, 2, 2, 0]));
}

/// Why a server of this build does not start with these variables.
fn refusals(variables: &[(&str, &str)]) -> Vec<String> {
    let pairs = variables.iter();
    let pairs = pairs.map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
    let env: Env<HashMap<String, String>> = Env::from_source(pairs.collect());
    let installed = Installation::of(&compose(), &env, &Version::new(0, 1, 0));
    installed.map_or_else(|Refusal(problems)| problems, |_| Vec::new())
}

#[test]
fn a_limit_that_cannot_be_read_stops_the_start() {
    let modules = ("PINLER_MODULES", "projects,research,usage");
    assert_eq!(
        refusals(&[modules, (LIMITS, r#"{"acme":3}"#)]),
        Vec::<String>::new()
    );
    let refused = refusals(&[modules, (LIMITS, "acme=3")]);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("Invalid PINLER_METERED_RUN_LIMITS."),
        "{refused:?}"
    );
    let refused = refusals(&[modules, (LIMITS, r#"{"acme":"3"}"#)]);
    assert!(
        refused[0].contains("Invalid PINLER_METERED_RUN_LIMITS entry."),
        "{refused:?}"
    );
}

#[test]
fn research_does_not_start_where_nothing_counts_the_month() {
    let refused = refusals(&[("PINLER_MODULES", "projects,research")]);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].starts_with("research requires usage.month@1"),
        "{refused:?}"
    );
}
