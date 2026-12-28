// SPDX-License-Identifier: Apache-2.0
//! The toolbox over the three made-up services of the catalog's tests: search, description, price.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use ever_pinler_catalog_api::{Amount, Cost};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::env::Env;
use ever_pinler_core::principal::Principal;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_http::Operations;
use ever_pinler_mod_toolbox::ToolboxModule;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Module as _, module_problems};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::tool::ToolPolicy;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use ever_pinler_tool_runner_api::{PollRequest, Priced, RunAnswer, RunRequest, ToolRunner};
use serde_json::{Value, json};

/// Answers every price with the same, and keeps what it was asked.
#[derive(Default)]
struct Pricing(Mutex<Vec<RunRequest>>);

#[async_trait]
impl ToolRunner for Pricing {
    async fn price(&self, _: &Call, request: RunRequest) -> Answer<Priced> {
        self.0.lock().expect("the list").push(request);
        let most = Cost {
            usd: Some(0.02),
            amounts: vec![Amount {
                amount: 1.0,
                unit: "credit".to_owned(),
            }],
            own: Vec::new(),
        };
        Ok(Priced {
            most,
            waits: false,
            longest_seconds: 30,
        })
    }

    async fn run(&self, _: &Call, _: RunRequest) -> Answer<RunAnswer> {
        Err(CallError::permanent("refused", "this runner only prices"))
    }

    async fn poll(&self, _: &Call, _: PollRequest) -> Answer<RunAnswer> {
        Err(CallError::permanent("refused", "this runner only prices"))
    }
}

struct Server {
    _database: TestDatabase,
    host: TestHost,
    runner: Arc<Pricing>,
}

fn made_up() -> String {
    let root = env!("CARGO_MANIFEST_DIR");
    format!("{root}/../../contracts/catalog/tests/files/made-up")
}

async fn server() -> Server {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let values = HashMap::from([("PINLER_CATALOG".to_owned(), made_up())]);
    let env = Env::from_source(values).declared(&ToolboxModule.manifest().env);
    let runner = Arc::new(Pricing::default());
    let host = TestHost::new(database.app().await)
        .env(env.expect("the setting"))
        .offer::<dyn ToolRunner>(runner.clone());
    Server {
        _database: database,
        host,
        runner,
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

    async fn get(&self, path: &str) -> (StatusCode, Value) {
        let [workspace, _] = two_workspaces();
        let request = Request::get(path).body(Body::empty()).expect("a request");
        self.send(&operator_of(&workspace), request).await
    }

    async fn post(&self, path: &str, body: &Value) -> (StatusCode, Value) {
        let [workspace, _] = two_workspaces();
        let request = Request::post(path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .expect("a request");
        self.send(&operator_of(&workspace), request).await
    }

    async fn ids(&self, path: &str) -> Vec<String> {
        let (status, found) = self.get(path).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        let found = found.as_array().expect("a list").iter();
        let ids = found.map(|one| one["id"].as_str().expect("an id").to_owned());
        ids.collect()
    }
}

#[test]
fn the_module_fits_together() {
    let found = module_problems(&ToolboxModule, &Version::new(0, 1, 0));
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn every_operation_is_a_tool_and_open_to_the_page_of_the_module() {
    let (_, document, problems) = ToolboxModule.router().into_parts();
    assert_eq!(problems, Vec::<String>::new());
    let declared = Operations::of(&document, None);
    let mut tools: Vec<String> = declared
        .iter()
        .filter_map(|one| match &one.policy.tool {
            ToolPolicy::Tool(note) => Some(note.name.to_string()),
            ToolPolicy::Exempt { .. } => None,
        })
        .collect();
    tools.sort();
    let names = [
        "check_tool_connection",
        "describe_job",
        "describe_recipe",
        "describe_tool",
        "draft_own_tools",
        "find_jobs",
        "find_tools",
        "get_people_search",
        "get_recipe_run",
        "get_tool_budget",
        "get_tool_connection",
        "get_tool_run",
        "list_own_tools",
        "list_recipe_runs",
        "list_recipes",
        "list_tool_connections",
        "list_tool_runs",
        "plan_recipe",
        "price_tool",
        "remove_own_tools",
        "remove_tool_connection",
        "run_job",
        "run_recipe",
        "run_tool",
        "set_own_tools",
        "set_people_search",
        "set_tool_budget",
        "set_tool_connection",
    ];
    assert_eq!(tools, names);
    let mut open: Vec<&str> = declared
        .iter()
        .filter(|one| one.policy.access.browser)
        .map(|one| one.id.as_str())
        .collect();
    open.sort_unstable();
    assert_eq!(
        open,
        [
            "checkToolConnection",
            "describeJob",
            "describeRecipe",
            "describeTool",
            "draftOwnTools",
            "findJobs",
            "findTools",
            "getPeopleSearch",
            "getRecipeRun",
            "getToolBudget",
            "getToolConnection",
            "getToolRun",
            "getToolRunFile",
            "listOwnTools",
            "listRecipeRuns",
            "listRecipes",
            "listToolConnections",
            "listToolRuns",
            "planRecipe",
            "priceTool",
            "removeOwnTools",
            "removeToolConnection",
            "runJob",
            "runRecipe",
            "runTool",
            "setOwnTools",
            "setPeopleSearch",
            "setToolBudget",
            "setToolConnection"
        ]
    );
}

#[tokio::test]
async fn tools_are_found_by_words_area_price_and_key() {
    let server = server().await;
    let every = server.ids("/v1/toolbox/tools").await;
    let all = [
        "gamma.list-build",
        "alpha.account",
        "beta.company-search",
        "alpha.email-find",
    ];
    assert_eq!(every, all, "those without a key first, then the cheaper");
    assert_eq!(
        server.ids("/v1/toolbox/tools?q=work+emails").await,
        ["alpha.email-find"]
    );
    assert_eq!(
        server.ids("/v1/toolbox/tools?q=email+finder").await,
        ["alpha.email-find"]
    );
    assert_eq!(
        server.ids("/v1/toolbox/tools?q=compan").await,
        [
            "gamma.list-build",
            "beta.company-search",
            "alpha.email-find"
        ]
    );
    assert_eq!(
        server.ids("/v1/toolbox/tools?q=list+of+companies").await,
        ["gamma.list-build", "beta.company-search"]
    );
    assert_eq!(
        server.ids("/v1/toolbox/tools?q=phone").await,
        Vec::<String>::new()
    );
    assert_eq!(
        server.ids("/v1/toolbox/tools?keyless=true").await,
        ["gamma.list-build"]
    );
    assert_eq!(
        server
            .ids("/v1/toolbox/tools?area=company&mostUsd=0.005")
            .await,
        ["gamma.list-build", "beta.company-search"]
    );
    assert_eq!(
        server.ids("/v1/toolbox/tools?mostUsd=0.01&q=email").await,
        Vec::<String>::new()
    );
    assert_eq!(
        server
            .ids("/v1/toolbox/tools?area=people&limit=1&offset=1")
            .await,
        ["alpha.email-find"]
    );
}

#[tokio::test]
async fn a_tool_is_described_with_its_example_in_the_shape_of_its_job() {
    let server = server().await;
    let (status, tool) = server.get("/v1/toolbox/tools/alpha.email-find").await;
    assert_eq!(status, StatusCode::OK, "{tool}");
    let expected = json!({
        "id": "alpha.email-find",
        "title": "Find a work email",
        "about": "Finds the work email of a person from the name and the domain of the company.",
        "job": "people.email.find",
        "service": { "id": "alpha", "title": "Alpha", "home": "https://alpha.test" },
        "areas": ["people"],
        "needsKey": true,
        "prices": [{ "per": "hit", "amount": 1.0, "unit": "credit", "usd": 0.02, "own": null, "plan": null }],
        "costFromUsd": 0.02,
        "personal": true,
        "effect": "read",
        "warning": null,
        "checked": "2026-12-20",
        "input": tool["input"],
        "output": tool["output"],
        "gives": "one",
        "example": {
            "input": { "domain": "example.com", "fullName": "Jane Roe" },
            "answer": { "email": "jane.roe@example.com", "confidence": 0.87, "checkedAt": "2026-12-20T09:00:00Z" },
        },
        "terms": tool["terms"],
    });
    assert_eq!(tool, expected);
    assert_eq!(tool["input"]["required"], json!(["domain"]));
    assert_eq!(tool["output"]["required"], json!(["email"]));

    let (status, missing) = server.get("/v1/toolbox/tools/alpha.phone-find").await;
    assert_eq!(
        (status, &missing["message"]),
        (StatusCode::NOT_FOUND, &json!("Tool was not found."))
    );
}

#[tokio::test]
async fn jobs_are_found_and_described_with_their_tools() {
    let server = server().await;
    assert_eq!(
        server.ids("/v1/toolbox/jobs").await,
        ["company.profile.search", "people.email.find"]
    );
    assert_eq!(
        server.ids("/v1/toolbox/jobs?q=email").await,
        ["people.email.find"]
    );
    assert_eq!(
        server.ids("/v1/toolbox/jobs?keyless=true").await,
        ["company.profile.search"]
    );
    let (status, job) = server.get("/v1/toolbox/jobs/company.profile.search").await;
    assert_eq!(status, StatusCode::OK, "{job}");
    let tools: Vec<&str> = job["toolList"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|tool| tool["id"].as_str().expect("an id"))
        .collect();
    assert_eq!(tools, ["gamma.list-build", "beta.company-search"]);
    assert_eq!(
        (&job["tools"], &job["keylessTools"], &job["gives"]),
        (&json!(2), &json!(1), &json!("list"))
    );
    let (status, _) = server.get("/v1/toolbox/jobs/company.phone.find").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_price_is_asked_of_the_runner_after_the_input_is_checked() {
    let server = server().await;
    let path = "/v1/toolbox/tools/alpha.email-find/price";
    let (status, refused) = server
        .post(path, &json!({ "input": { "fullName": "Jane Roe" } }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["message"], "Check the input of the tool.");
    assert!(server.runner.0.lock().expect("the list").is_empty());

    let input = json!({ "input": { "domain": "example.com", "fullName": "Jane Roe" } });
    let (status, priced) = server.post(path, &input).await;
    assert_eq!(status, StatusCode::OK, "{priced}");
    let expected = json!({
        "mostUsd": 0.02,
        "mostOwn": [],
        "most": [{ "amount": 1.0, "unit": "credit" }],
        "waits": false,
        "longestSeconds": 30,
    });
    assert_eq!(priced, expected);
    let asked = server.runner.0.lock().expect("the list");
    assert_eq!(asked.len(), 1);
    assert_eq!(
        (asked[0].tool.id.as_str(), asked[0].provider.id.as_str()),
        ("alpha.email-find", "alpha")
    );
    assert_eq!(asked[0].input["domain"], "example.com");
}
