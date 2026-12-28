// SPDX-License-Identifier: Apache-2.0
//! Every tool of the module `site-data` over the protocol, against the module itself on the made-up source: what an
//! agent reads, call by call, as `tests/golden/site-data/tools.json` keeps it. Ids are random, so each one stands as
//! `<id:n>`, numbered in the order it first appears.
//!
//! The made-up source answers as on the day of `TEST_NOW`. Its first import, of three months, runs as the worker would
//! run it, so the reading tools have days to show. When an answer changes on purpose, the test writes `tools.json.new` beside the
//! file; it replaces the file once it was read.
//!
//! It lives here because only the composition root names a module.
#![cfg(feature = "site-data")]
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

mod agent;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::Request;
use ever_pinler_content_api::ContentPlan;
use ever_pinler_content_api::testing::{FakeContent, SAMPLE as CONTENT_SAMPLE};
use ever_pinler_core::env::Env;
use ever_pinler_core::principal::Principal;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_mod_site_data::SiteDataModule;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Module as _, tools_of};
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_research_api::Research;
use ever_pinler_research_api::testing::{FakeResearch, SAMPLE as RESEARCH_SAMPLE};
use ever_pinler_site_source_api::fake::FakeSource;
use ever_pinler_site_source_api::{Day, SiteSource};
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::agent::Agent;

/// The project of the fakes' files, which the project of the test takes the place of.
const FILE_PROJECT: &str = "01955000-0000-7000-8000-00000000d001";
/// The project of the test.
const PROJECT: Uuid = Uuid::from_u128(0x5173);
/// The plugin id the test host answers for every source.
const SOURCE: &str = "offered-by-the-test";

/// The module on its own database, with the made-up source and the fakes of the services it uses.
async fn host(database: &TestDatabase) -> TestHost {
    let [acme, _] = two_workspaces();
    let fake = FakeSource::sample().expect("the sample");
    fake.set_today(Day(TEST_NOW.date()));
    let projects = FakeProjects::new(Arc::new(FakeIdentity::new()));
    projects.add(Project {
        id: ProjectId::from(PROJECT),
        workspace_id: acme.id,
        name: "Example".to_owned(),
        domain: "example.com".to_owned(),
        market: "US".to_owned(),
        language: "en".to_owned(),
        created_at: TEST_NOW,
    });
    let project = PROJECT.to_string();
    let research = RESEARCH_SAMPLE.replace(FILE_PROJECT, &project);
    let research = FakeResearch::from_file(&research).expect("the research file");
    let content = CONTENT_SAMPLE.replace(FILE_PROJECT, &project);
    let content = FakeContent::from_file(&content).expect("the content file");
    let source: Arc<dyn SiteSource> = Arc::new(fake);
    let settings = HashMap::from([
        (
            "PINLER_SITE_DATA_FIRST_IMPORT_MONTHS".to_owned(),
            "3".to_owned(),
        ),
        (
            "PINLER_SITE_DATA_DAYS_PER_ATTEMPT".to_owned(),
            "120".to_owned(),
        ),
    ]);
    let settings = Env::from_source(settings).declared(&SiteDataModule.manifest().env);
    TestHost::new(database.app().await)
        .env(settings.expect("the settings"))
        .offer::<dyn Projects>(Arc::new(projects))
        .offer::<dyn SiteSource>(source)
        .offer::<dyn Research>(Arc::new(research))
        .offer::<dyn ContentPlan>(Arc::new(content))
}

/// An agent whose calls the module answers as it answers the owner of the first workspace.
fn agent(host: Arc<TestHost>, owner: Principal) -> Agent {
    let api = Router::new().fallback(move |request: Request<Body>| {
        let (host, owner) = (host.clone(), owner.clone());
        async move { host.send(&SiteDataModule, Some(&owner), request).await }
    });
    Agent::new(&SiteDataModule, api)
}

/// Runs every queued import, as the worker would, until none is left.
async fn run_imports(host: &TestHost) {
    let declared = SiteDataModule.jobs();
    let import = declared
        .iter()
        .find(|job| job.kind.as_str() == "import")
        .expect("the import job");
    let cx = host.context(&SiteDataModule);
    let mut done = 0;
    loop {
        let jobs = host.jobs();
        let waiting: Vec<_> = jobs
            .iter()
            .filter(|job| job.kind.as_str() == "import")
            .skip(done)
            .collect();
        if waiting.is_empty() {
            return;
        }
        for job in &waiting {
            import.handler.run(&cx, job).await.expect("an import");
        }
        done += waiting.len();
    }
}

/// The same value with every id as `<id:n>`, numbered in the order the ids first appear.
fn numbered(value: &Value, ids: &mut BTreeMap<String, usize>) -> Value {
    match value {
        Value::String(text) if Uuid::parse_str(text).is_ok() && text.len() == 36 => {
            let next = ids.len() + 1;
            let number = *ids.entry(text.clone()).or_insert(next);
            Value::String(format!("<id:{number}>"))
        }
        Value::Array(items) => Value::Array(items.iter().map(|item| numbered(item, ids)).collect()),
        Value::Object(members) => {
            let members = members
                .iter()
                .map(|(name, member)| (name.clone(), numbered(member, ids)));
            Value::Object(members.collect())
        }
        other => other.clone(),
    }
}

/// Each tool once or more, in the order a person would work, and what it answered.
async fn every_call(agent: &Agent, host: &TestHost) -> Vec<Value> {
    let project = PROJECT.to_string();
    let with = |more: Value| {
        let mut input = json!({ "projectId": project });
        for (name, value) in more.as_object().expect("members") {
            input[name] = value.clone();
        }
        input
    };
    let week = json!({ "from": "2026-02-23", "to": "2026-03-01" });
    let connecting: Vec<(&str, Value)> = vec![
        ("list_site_data_sources", with(json!({}))),
        (
            "connect_site_data",
            with(json!({ "pluginId": SOURCE, "property": "sc-domain:example.com" })),
        ),
    ];
    let mut answers = Vec::new();
    for (tool, input) in connecting {
        answers.push(one(agent, tool, input).await);
    }
    run_imports(host).await;
    let reads: Vec<(&str, Value)> = vec![
        ("get_site_data_status", with(json!({}))),
        (
            "list_search_performance",
            with(
                json!({ "from": week["from"], "to": week["to"], "points": "week", "group": "query", "limit": 25 }),
            ),
        ),
        (
            "list_search_movers",
            with(json!({ "from": week["from"], "to": week["to"], "group": "page", "limit": 25 })),
        ),
        ("list_search_opportunities", with(json!({ "limit": 25 }))),
        (
            "list_visits",
            with(
                json!({ "from": week["from"], "to": week["to"], "points": "week", "group": "channel", "limit": 25 }),
            ),
        ),
        (
            "list_answer_engine_visits",
            with(json!({ "from": week["from"], "to": week["to"], "limit": 25 })),
        ),
        (
            "inspect_pages",
            with(json!({ "addresses": ["https://example.com/", "https://example.com/shoes"] })),
        ),
        ("list_index_states", with(json!({ "limit": 25 }))),
        ("get_site_data_brand_terms", with(json!({}))),
        (
            "save_site_data_brand_terms",
            with(json!({ "terms": ["Example", "example shop"] })),
        ),
        (
            "send_search_opportunities",
            with(json!({
                "to": "content",
                "rows": [{ "kind": "almost_there", "query": "blue running shoes" }]
            })),
        ),
        (
            "start_site_data_import",
            with(json!({ "pluginId": SOURCE, "from": "2026-02-01", "to": "2026-02-07" })),
        ),
        ("disconnect_site_data", with(json!({ "pluginId": SOURCE }))),
        ("list_site_data_sources", with(json!({}))),
    ];
    for (tool, input) in reads {
        answers.push(one(agent, tool, input).await);
    }
    answers
}

/// What a tool answered, read as JSON where it is JSON, and whether it is an error.
async fn one(agent: &Agent, tool: &str, input: Value) -> Value {
    let (text, failed) = agent.call(tool, &input).await;
    let answer = serde_json::from_str(&text).unwrap_or(Value::String(text));
    json!({ "tool": tool, "input": input, "isError": failed, "answer": answer })
}

fn golden() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/site-data/tools.json")
}

#[tokio::test]
async fn every_tool_of_site_data_answers_an_agent_as_it_did() {
    let database = TestDatabase::migrated(SiteDataModule.migrations()).await;
    let host = Arc::new(host(&database).await);
    let [acme, _] = two_workspaces();
    let agent = agent(host.clone(), operator_of(&acme));
    let answers = every_call(&agent, &host).await;
    let tools: Vec<&str> = answers
        .iter()
        .filter_map(|row| row["tool"].as_str())
        .collect();
    let (declared, _) = tools_of(&SiteDataModule);
    for tool in &declared {
        let name = tool.note.name.as_str();
        assert!(tools.contains(&name), "{name} is not called");
    }
    let mut ids = BTreeMap::new();
    let answered = numbered(&Value::Array(answers), &mut ids);
    let mut written = serde_json::to_string_pretty(&answered).expect("JSON");
    written.push('\n');
    let path = golden();
    let kept = std::fs::read_to_string(&path).unwrap_or_default();
    let same = kept.replace("\r\n", "\n") == written;
    let new = path.with_extension("json.new");
    if !same {
        std::fs::write(&new, &written).expect("the new answers");
    }
    assert!(
        same,
        "the answers differ from {}; read {} and replace the file",
        path.display(),
        new.display()
    );
}
