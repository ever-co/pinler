// SPDX-License-Identifier: Apache-2.0
//! Research with a supplier that is a plugin: an estimate, a run and a schedule on a real host, and whose account pays.

use std::sync::{Arc, Mutex};

use axum::http::{Method, StatusCode};
use ever_pinler_api::compose;
use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Principal, Workspace, WorkspaceKind};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use ever_pinler_plugin_api::{Capability, EnvVar};
use ever_pinler_plugin_research_fake::ResearchFake;
use ever_pinler_research_provider_api::ResearchProvider;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};
use time::Duration;
use uuid::Uuid;

use crate::server::Server;

/// The variable that holds the key of the operator.
const KEY: &str = "PINLER_MADE_UP_SUPPLIER_KEY";
const OPERATORS_KEY: &str = "operators-key";

/// The made-up supplier, which asks for a key. It writes down with which key it was built each time.
struct WithKey {
    supplier: ResearchFake,
    built_with: Arc<Mutex<Vec<Option<String>>>>,
}

#[async_trait]
impl Plugin for WithKey {
    fn manifest(&self) -> Manifest {
        let key = CredentialField::secret("key", "Key").or_variable(KEY);
        self.supplier
            .manifest()
            .env(EnvVar::optional(KEY, "The key of the made-up supplier.").secret())
            .credentials(CredentialsSchema::new(vec![key]))
            .capability(Capability::Secrets(vec!["key".into()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        let supplier = self.supplier.clone();
        let built_with = Arc::clone(&self.built_with);
        registrar.provide::<dyn ResearchProvider>(move |host| {
            let key = host.secret("key").ok();
            let key = key.map(|key| key.reveal().to_owned());
            built_with.lock().expect("the keys").push(key);
            Ok(supplier.provider())
        });
    }
}

fn made_up_supplier() -> ResearchFake {
    ResearchFake::built_in("metered-sample").expect("a made-up supplier")
}

fn measure() -> Value {
    json!({ "providerId": "metered-sample", "capability": "measure", "input": { "samples": 2, "term": "salon booking" } })
}

fn every_hour() -> Value {
    let mut body = measure();
    body["intervalMinutes"] = json!(60);
    body
}

/// A project of somebody, and the requests about it.
pub(crate) struct Project<'a> {
    server: &'a Server,
    owner: Principal,
    path: String,
}

impl<'a> Project<'a> {
    pub(crate) async fn of(server: &'a Server, owner: Principal) -> Self {
        let product = json!({ "name": "Slotwise", "domain": "example.com" });
        let asked = (Method::POST, "/v1/projects");
        let (status, made) = server.ask(&owner, asked, Some(product)).await;
        assert_eq!(status, StatusCode::CREATED, "{made}");
        let id = made["id"].as_str().expect("an id");
        let path = format!("/v1/projects/{id}");
        Self {
            server,
            owner,
            path,
        }
    }

    pub(crate) async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        let path = format!("{}/{path}", self.path);
        let asked = (Method::POST, path.as_str());
        self.server.ask(&self.owner, asked, Some(body)).await
    }

    /// The runs of the project, each with its status and what it measured.
    async fn runs(&self) -> Vec<Value> {
        let runs = self.whole_runs().await;
        let measured = runs.iter().map(|run| {
            let measured = &run["observations"][0];
            json!([run["status"], measured["label"], measured["value"]])
        });
        measured.collect()
    }

    /// The runs of the project as the server answers them, the newest first.
    pub(crate) async fn whole_runs(&self) -> Vec<Value> {
        let path = format!("{}/runs", self.path);
        let asked = (Method::GET, path.as_str());
        let (status, runs) = self.server.ask(&self.owner, asked, None).await;
        assert_eq!(status, StatusCode::OK, "{runs}");
        runs.as_array().expect("a list").clone()
    }
}

#[tokio::test]
async fn an_estimate_a_run_and_a_schedule_reach_a_supplier_that_is_a_plugin() {
    let server = Server::start(&compose().plugin(made_up_supplier()), &[]).await;
    let [acme, _] = two_workspaces();
    let project = Project::of(&server, operator_of(&acme)).await;

    let (status, estimate) = project.post("estimates", measure()).await;
    assert_eq!(status, StatusCode::CREATED, "{estimate}");
    let (status, price) = project.post("runs/price", measure()).await;
    assert_eq!(status, StatusCode::OK, "{price}");
    assert_eq!(
        [&estimate["plannedCalls"], &price["plannedCalls"]],
        [2, 2],
        "both read the plan of the supplier"
    );
    assert_eq!(project.runs().await, Vec::<Value>::new());

    let (status, run) = project.post("runs", measure()).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{run}");
    server.work_after(Duration::ZERO).await;
    let completed = json!(["completed", "salon booking", 2]);
    assert_eq!(project.runs().await, std::slice::from_ref(&completed));

    let (status, schedule) = project.post("schedules", every_hour()).await;
    assert_eq!(status, StatusCode::CREATED, "{schedule}");
    server.work_after(Duration::ZERO).await;
    assert_eq!(project.runs().await.len(), 1, "its first run waits an hour");
    server.work_after(Duration::HOUR).await;
    assert_eq!(project.runs().await, [completed.clone(), completed]);
}

#[tokio::test]
async fn the_key_of_the_operator_plans_and_runs_only_where_the_workspace_may_spend_it() {
    let built_with = Arc::new(Mutex::new(Vec::new()));
    let supplier = WithKey {
        supplier: made_up_supplier(),
        built_with: Arc::clone(&built_with),
    };
    let server = Server::start(&compose().plugin(supplier), &[(KEY, OPERATORS_KEY)]).await;
    let built = || std::mem::take(&mut *built_with.lock().expect("the keys"));

    let [acme, _] = two_workspaces();
    let ours = Project::of(&server, operator_of(&acme)).await;
    let (status, run) = ours.post("runs", measure()).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{run}");
    server.work_after(Duration::ZERO).await;
    assert_eq!(
        ours.runs().await,
        [json!(["completed", "salon booking", 2])]
    );
    let keys = built();
    assert!(!keys.is_empty(), "the supplier was built for it");
    let is_operators = |key: &Option<String>| key.as_deref() == Some(OPERATORS_KEY);
    assert!(keys.iter().all(is_operators), "{keys:?}");

    let personal = Workspace {
        id: WorkspaceId(Uuid::from_u128(0x0195_5000_0000_7000_8000_0000_0000_beef)),
        name: WorkspaceName::from_static("dana"),
        kind: WorkspaceKind::Personal,
    };
    server.add(&personal).await;
    let theirs = Project::of(&server, operator_of(&personal)).await;
    let (status, estimate) = theirs.post("estimates", measure()).await;
    assert_eq!(status, StatusCode::CREATED, "{estimate}");
    assert_eq!(estimate["plannedCalls"], 2);
    for (path, body) in [
        ("runs", measure()),
        ("runs/price", measure()),
        ("schedules", every_hour()),
    ] {
        let (status, refused) = theirs.post(path, body).await;
        assert_eq!(
            (status, refused["code"].as_str()),
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Some("provider_not_configured")
            ),
            "{path}: {refused}"
        );
    }
    server.work_after(Duration::HOUR).await;
    assert_eq!(theirs.runs().await, Vec::<Value>::new());
    assert_eq!(built(), [None], "one plan, with nobody's key");
}
