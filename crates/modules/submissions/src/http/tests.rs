// SPDX-License-Identifier: Apache-2.0
//! What somebody who calls the operations gets, against the tables, a made-up catalog and a project service without a
//! database.

mod authority;
mod campaign;
mod check;
mod connection;
mod decisions;
mod demo;
mod discovery;
mod distribution;
mod facts;
mod journalists;
mod life;
mod link_back;
mod links;
mod local;
mod parts;
mod persons;
mod plan;
mod prepare;
mod press;
mod proposals;
mod ranking;
mod readiness;
mod refusals;
mod schedule;
mod send;
mod sending;
mod source;
mod suggest;
mod summary;
mod tools;
mod ways;
mod weekly;

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use ever_pinler_alerts_api::AlertRules;
use ever_pinler_alerts_api::testing::FakeAlertRules;
use ever_pinler_auth::Grants;
use ever_pinler_core::async_trait;
use ever_pinler_core::env::Env;
use ever_pinler_core::id::IdGenerator;
use ever_pinler_core::name::PluginId;
use ever_pinler_core::principal::{Principal, Workspace};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_destination_api::{DestinationMethod, Method as Way};
use ever_pinler_destinations::methods::GithubMethod;
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_mentions_api::Mentions;
use ever_pinler_mentions_api::testing::FakeMentions;
use ever_pinler_model_api::ModelChat;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Module, Parts};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::{Manifest, Offer};
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::{Project, ProjectId, Projects};
use ever_pinler_research_api::Research;
use ever_pinler_research_api::testing::FakeResearch;
use ever_pinler_research_data_api::ResearchData;
use ever_pinler_research_data_api::testing::FakeResearchData;
use ever_pinler_source_control_api::SourceControl;
use ever_pinler_submissions_api::Submissions;
use ever_pinler_submissions_api::testing::{conformance, made_up_profile};
use ever_pinler_test_utils::{CountedIds, TEST_NOW, operator_of, two_workspaces};
use ever_pinler_vault::Vault;
use serde_json::{Value, json};

use sea_orm::ActiveValue::Set;
use sea_orm::EntityTrait;

use crate::SubmissionsModule;
use crate::catalogue::{CATALOG, settings};
use crate::profiles::{Content, save};
use crate::tables::entry;
use crate::tables::kinds::State as EntryState;
use source::MadeUpSource;

/// The catalog of these tests: three made-up destinations.
const MADE_UP_CATALOG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/catalog");

struct Server {
    database: TestDatabase,
    host: TestHost,
    projects: Arc<FakeProjects>,
    source: Arc<MadeUpSource>,
    ids: CountedIds,
}

async fn server() -> Server {
    built(Setup::default()).await
}

/// What a test adds to the host: answers of other servers, settings, and the research of the installation.
#[derive(Default)]
struct Setup {
    outbound: Option<Arc<dyn Outbound>>,
    settings: Vec<(&'static str, String)>,
    research: Option<Arc<FakeResearch>>,
    research_data: Option<Arc<FakeResearchData>>,
    alert_rules: Option<Arc<FakeAlertRules>>,
    mentions: Option<FakeMentions>,
    model: Option<Arc<dyn ModelChat>>,
    parts: Option<Arc<dyn Parts>>,
    vault: Option<Arc<dyn Vault>>,
    /// The installation was built without the plugin that sends through GitHub.
    without_github: bool,
}

/// The manifest of the plugin that sends through GitHub, as far as the module reads it.
fn github_plugin() -> Manifest {
    let offers = [Way::GithubPullRequest, Way::GithubIssue];
    let offers = offers.map(|way| Offer::new(way.as_str(), "Sends an entry to a list on GitHub."));
    Manifest::plugin(
        PluginId::from_static("example.destination.github"),
        "Lists on GitHub",
        "Sends entries to lists on GitHub.",
        Version::new(0, 1, 0),
    )
    .offers::<dyn DestinationMethod>(offers.to_vec())
    .uses::<dyn SourceControl>()
}

async fn built(setup: Setup) -> Server {
    let database = TestDatabase::migrated(SubmissionsModule.migrations()).await;
    let projects = Arc::new(FakeProjects::new(Arc::new(FakeIdentity::new())));
    let mut values: HashMap<String, String> =
        HashMap::from([(CATALOG.to_owned(), MADE_UP_CATALOG.to_owned())]);
    for (name, value) in setup.settings {
        values.insert(name.to_owned(), value);
    }
    let env = Env::from_source(values).declared(&settings());
    let source = Arc::new(MadeUpSource::default());
    let mut host = TestHost::new(database.app().await)
        .offer::<dyn Projects>(projects.clone())
        .offer::<dyn SourceControl>(source.clone())
        .env(env.expect("the settings"));
    if !setup.without_github {
        host = host.plugin::<dyn DestinationMethod>(github_plugin(), Arc::new(GithubMethod));
    }
    if let Some(outbound) = setup.outbound {
        host = host.outbound(outbound);
    }
    if let Some(research) = setup.research {
        host = host.offer::<dyn Research>(research);
    }
    if let Some(research) = setup.research_data {
        host = host.offer::<dyn ResearchData>(research);
    }
    if let Some(rules) = setup.alert_rules {
        host = host.offer::<dyn AlertRules>(rules);
    }
    if let Some(mentions) = setup.mentions {
        host = host.offer::<dyn Mentions>(Arc::new(mentions));
    }
    if let Some(model) = setup.model {
        host = host.offer::<dyn ModelChat>(model);
    }
    if let Some(parts) = setup.parts {
        host = host.parts(parts);
    }
    if let Some(vault) = setup.vault {
        host = host.vault(vault);
    }
    Server {
        database,
        host,
        projects,
        source,
        ids: CountedIds::default(),
    }
}

impl Server {
    /// A new project of this workspace, with no profile.
    fn project(&self, workspace: &Workspace) -> ProjectId {
        let id = ProjectId::from(self.ids.next());
        self.projects.add(Project {
            id,
            workspace_id: workspace.id,
            name: "Pg Bridge".to_owned(),
            domain: "pg-bridge.example.com".to_owned(),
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
        let request = Request::builder().method(method).uri(path);
        self.send_built(caller, request, body, false).await
    }

    /// Sends a request with a request key, through the guard of the server, which reads the key.
    async fn send_keyed(
        &self,
        caller: &Principal,
        path: &str,
        key: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let request = Request::builder().method(Method::POST).uri(path);
        let request = request.header("idempotency-key", key);
        self.send_built(caller, request, Some(body), true).await
    }

    async fn send_built(
        &self,
        caller: &Principal,
        request: axum::http::request::Builder,
        body: Option<Value>,
        guarded: bool,
    ) -> (StatusCode, Value) {
        let request = match body {
            Some(body) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        };
        let request = request.expect("a request");
        let answer = if guarded {
            let grants = Grants::default();
            let sent = self
                .host
                .send_guarded(&SubmissionsModule, grants, Some(caller), request);
            sent.await
        } else {
            self.host
                .send(&SubmissionsModule, Some(caller), request)
                .await
        };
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
}

fn the_profile() -> Value {
    json!({
        "name": "  Pg Bridge ",
        "kind": "mcp-server",
        "summary": "Query PostgreSQL databases from any MCP client.",
        "description": "A server that exposes read-only PostgreSQL queries.",
        "websiteUrl": "https://pg-bridge.example.com",
        "repositoryUrl": "https://github.com/example-org/pg-bridge/",
        "license": "MIT",
        "pricing": "open-source",
        "openSource": true,
        "categories": ["databases"],
    })
}

#[tokio::test]
async fn the_catalog_is_searched_by_text_and_kind_in_the_order_of_names() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let caller = operator_of(&acme);
    let (status, all) = server
        .send(&caller, Method::GET, "/v1/destinations", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{all}");
    let names: Vec<&str> = all
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|one| one["name"].as_str())
        .collect();
    assert_eq!(
        names,
        ["Awesome Databases", "Closed Example", "Example Directory"]
    );
    let first = &all[0];
    assert_eq!(first["kind"], "curated-list");
    assert_eq!(first["description"], "Tools that read and query databases.");
    assert_eq!(first["generatedText"], "allowed");
    assert_eq!(
        first["throughput"],
        json!({ "mergedPullRequests90d": 9, "measuredAt": "2026-12-01" })
    );
    assert_eq!(first["review"], Value::Null);
    assert_eq!(all[1]["verifiedAt"], Value::Null);
    assert_eq!(all[1]["stale"], true, "a playbook without a day is stale");
    assert_eq!(all[2]["cost"], "freemium");

    let path = "/v1/destinations?q=%20SQL%20&kind=curated-list";
    let (_, found) = server.send(&caller, Method::GET, path, None).await;
    let ids: Vec<&str> = found
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|one| one["id"].as_str())
        .collect();
    assert_eq!(ids, ["github:example-org/awesome-databases"]);
    let path = "/v1/destinations?limit=1&offset=2";
    let (_, page) = server.send(&caller, Method::GET, path, None).await;
    assert_eq!(page[0]["id"], "directory:example");

    let (status, refused) = server
        .send(&caller, Method::GET, "/v1/destinations?kind=shop", None)
        .await;
    assert_eq!(
        (status, refused["message"].as_str()),
        (StatusCode::BAD_REQUEST, Some("Unknown destination kind."))
    );
    let long = format!("/v1/destinations?q={}", "a".repeat(121));
    let (status, refused) = server.send(&caller, Method::GET, &long, None).await;
    let sentence = refused["message"].as_str();
    assert_eq!(
        (status, sentence),
        (
            StatusCode::BAD_REQUEST,
            Some("Search text is limited to 120 characters.")
        )
    );
}

#[tokio::test]
async fn a_destination_is_read_with_its_playbook() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let caller = operator_of(&acme);
    let path = "/v1/destinations/lookup?id=directory:example";
    let (status, found) = server.send(&caller, Method::GET, path, None).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(found["method"], "web-form");
    assert_eq!(found["automation"], "prepared");
    assert_eq!(found["review"]["days"], 7);
    assert_eq!(
        found["playbook"]["form"]["url"],
        "https://directory.example.com/submit"
    );
    assert_eq!(
        found["playbook"]["staleAfterDays"], 60,
        "the playbook is answered with its defaults"
    );

    let path = "/v1/destinations/lookup?id=directory:nowhere";
    let (status, missing) = server.send(&caller, Method::GET, path, None).await;
    let sentence = missing["message"].as_str();
    assert_eq!(
        (status, sentence),
        (StatusCode::NOT_FOUND, Some("Destination was not found."))
    );
}

#[tokio::test]
async fn a_profile_is_saved_and_its_revision_rises_only_with_a_change() {
    let server = server().await;
    let [acme, birch] = two_workspaces();
    let caller = operator_of(&acme);
    let project = server.project(&acme);
    let path = format!("/v1/projects/{}/profile", project.uuid());
    let (status, none) = server.send(&caller, Method::GET, &path, None).await;
    let sentence = none["message"].as_str();
    assert_eq!(
        (status, sentence),
        (
            StatusCode::NOT_FOUND,
            Some("This project has no product profile yet.")
        )
    );

    let (status, saved) = server
        .send(&caller, Method::PUT, &path, Some(the_profile()))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["revision"], 1);
    assert_eq!(saved["name"], "Pg Bridge", "the name is trimmed");
    assert_eq!(
        saved["repositoryUrl"],
        "https://github.com/example-org/pg-bridge"
    );
    assert_eq!(saved["facts"], Value::Null);
    assert_eq!(saved["projectId"], project.uuid().to_string());
    assert_eq!(saved["createdAt"], "2026-03-02T09:00:00.000Z");

    let (_, again) = server
        .send(&caller, Method::PUT, &path, Some(the_profile()))
        .await;
    assert_eq!(again["revision"], 1, "the same values change nothing");
    let mut changed = the_profile();
    changed["summary"] = json!("Read PostgreSQL from any agent.");
    let (_, changed) = server
        .send(&caller, Method::PUT, &path, Some(changed))
        .await;
    assert_eq!(changed["revision"], 2);
    let (_, read) = server.send(&caller, Method::GET, &path, None).await;
    assert_eq!(read, changed);

    let other = operator_of(&birch);
    let (status, hidden) = server.send(&other, Method::GET, &path, None).await;
    let sentence = hidden["message"].as_str();
    assert_eq!(
        (status, sentence),
        (StatusCode::NOT_FOUND, Some("Project was not found."))
    );
}

#[tokio::test]
async fn a_profile_is_refused_with_the_old_sentences() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let caller = operator_of(&acme);
    let project = server.project(&acme);
    let path = format!("/v1/projects/{}/profile", project.uuid());
    let refused = |member: &str, value: Value| {
        let mut profile = the_profile();
        profile[member] = value;
        profile
    };
    let cases = [
        (
            refused("websiteUrl", json!("http://pg-bridge.example.com")),
            "websiteUrl must be a URL address",
        ),
        (
            refused("repositoryUrl", json!("https://gitlab.example.com/a/b")),
            "Give the repository as https://github.com/owner/name.",
        ),
        (
            refused("repositoryUrl", json!("https://github.com/example-org/..")),
            "Give the repository as https://github.com/owner/name.",
        ),
        (
            refused("name", json!("   ")),
            "name must be longer than or equal to 1 characters",
        ),
        (
            refused("kind", json!("shop")),
            "kind must be one of the following values: mcp-server, ai-agent, library, cli, developer-tool, web-app, saas, api, dataset, plugin, mobile-app, desktop-app, template, other",
        ),
        (
            refused("categories", json!(vec!["a"; 13])),
            "categories must contain no more than 12 elements",
        ),
        (
            refused("openSource", json!("yes")),
            "openSource must be a boolean value",
        ),
    ];
    for (body, sentence) in cases {
        let (status, answer) = server.send(&caller, Method::PUT, &path, Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
        assert_eq!(answer["message"], sentence);
    }
}

struct Bench {
    server: Server,
}

#[async_trait]
impl conformance::Bench for Bench {
    fn service(&self) -> Arc<dyn Submissions> {
        self.server
            .host
            .service::<dyn Submissions>(&SubmissionsModule)
    }

    async fn with_profile(&self, workspace: &Workspace) -> ProjectId {
        let project = self.server.project(workspace);
        let profile = made_up_profile(project);
        let content = Content {
            name: profile.name,
            kind: profile.kind,
            summary: profile.summary,
            description: profile.description,
            website_url: profile.website_url,
            repository_url: profile.repository_url,
            license: profile.license,
            pricing: profile.pricing,
            open_source: profile.open_source,
            categories: profile.categories,
        };
        let scope = TenantScope::for_workspace(workspace.id);
        let txn = self.server.database.app().await.tenant_txn(&scope).await;
        let txn = txn.expect("a transaction");
        let saved = save(&txn, project, content, TEST_NOW).await.expect("saved");
        assert!(saved.is_some(), "a first save");
        txn.commit().await.expect("committed");
        project
    }

    async fn without_profile(&self, workspace: &Workspace) -> ProjectId {
        self.server.project(workspace)
    }
}

#[tokio::test]
async fn the_profiles_keep_the_rules_of_their_contract() {
    let bench = Bench {
        server: server().await,
    };
    conformance::service(&bench).await;
}

/// The copy of the catalog this repository keeps: a bundle, read as an installation reads it.
const KEPT_CATALOG: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../catalog/pinler-catalog.json.zst"
);

#[test]
fn every_destination_of_the_kept_catalog_is_read() {
    let catalogue = crate::catalogue::load(KEPT_CATALOG, "").expect("the kept catalog");
    let lock: Value = serde_json::from_str(include_str!("../../../../../catalog/lock.json"))
        .expect("catalog lock");
    assert_eq!(lock["counts"]["destinations"], catalogue.len());
    let found = catalogue.get("directory:example");
    assert!(
        found.is_none(),
        "the made-up destinations stay in the tests"
    );
}

/// A content hash of made-up content.
const HASH: &str = "4f2a9c1e7b3d5f60a8c2e4b6d8f0a1c3e5b7d9f1a3c5e7b9d1f3a5c7e9b1d3f5";

impl Server {
    /// A draft entry of the project for the made-up directory, as preparing leaves it, after its profile.
    async fn draft(&self, workspace: &Workspace, project: ProjectId, problems: Value) -> String {
        let caller = operator_of(workspace);
        let profile = format!("/v1/projects/{}/profile", project.uuid());
        let (status, saved) = self
            .send(&caller, Method::PUT, &profile, Some(the_profile()))
            .await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        let change = json!({
            "destinationId": "directory:example", "destinationRevision": 2, "method": "web-form",
            "automation": "prepared", "repository": null, "base": null, "branch": null, "file": null,
            "entry": null, "line": null, "before": null, "after": null, "section": null, "content": null,
            "pullRequest": null, "issue": null, "form": { "url": "https://directory.example.com/submit" },
            "checklist": ["Use the product's own words."],
        });
        let id = self.ids.next();
        let row = entry::ActiveModel {
            id: Set(id),
            workspace_id: Set(workspace.id.uuid()),
            project_id: Set(project.uuid()),
            destination_id: Set("directory:example".to_owned()),
            destination_revision: Set(2),
            profile_revision: Set(1),
            state: Set(EntryState::Draft),
            route: Set(None),
            section: Set(None),
            entry_override: Set(None),
            description_override: Set(None),
            plan: Set(None),
            change: Set(change),
            content_hash: Set(HASH.to_owned()),
            problems: Set(problems),
            sections: Set(Vec::new()),
            request_key: Set(None),
            approved_hash: Set(None),
            approved_at: Set(None),
            receipt_kind: Set(None),
            receipt_url: Set(None),
            receipt_number: Set(None),
            error: Set(None),
            last_checked_at: Set(None),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        };
        let scope = TenantScope::for_workspace(workspace.id);
        let txn = self.database.app().await.tenant_txn(&scope).await;
        let txn = txn.expect("a transaction");
        entry::Entity::insert(row)
            .exec_without_returning(txn.conn())
            .await
            .expect("an entry");
        txn.commit().await.expect("committed");
        id.to_string()
    }
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "one entry from its draft to its listing page, step by step"
)]
async fn an_entry_is_approved_handed_over_and_recorded() {
    let server = server().await;
    let [acme, birch] = two_workspaces();
    let caller = operator_of(&acme);
    let project = server.project(&acme);
    let id = server.draft(&acme, project, json!([])).await;
    let entries = format!("/v1/projects/{}/submissions", project.uuid());
    let entry = format!("{entries}/{id}");

    let (status, listed) = server.send(&caller, Method::GET, &entries, None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed[0]["id"], id.as_str());
    assert_eq!(listed[0]["state"], "draft");
    assert_eq!(listed[0]["receipt"], Value::Null);
    assert_eq!(listed[0]["destination"]["name"], "Example Directory");
    let (_, drafts) = server
        .send(
            &caller,
            Method::GET,
            &format!("{entries}?state=draft"),
            None,
        )
        .await;
    assert_eq!(drafts.as_array().map(Vec::len), Some(1));
    let (_, sent) = server
        .send(&caller, Method::GET, &format!("{entries}?state=sent"), None)
        .await;
    assert_eq!(sent, json!([]));

    let (status, early) = server
        .send(&caller, Method::GET, &format!("{entry}/handoff"), None)
        .await;
    assert_eq!(
        (status, early["message"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("Approve the entry before sending it.")
        )
    );
    let other = "0".repeat(64);
    let (status, stale) = server
        .send(
            &caller,
            Method::POST,
            &format!("{entry}/approve"),
            Some(json!({ "contentHash": other })),
        )
        .await;
    assert_eq!(
        (status, stale["message"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("The entry changed since it was shown. Review it again before approving it.")
        )
    );
    let approve = Some(json!({ "contentHash": HASH }));
    let (status, approved) = server
        .send(
            &caller,
            Method::POST,
            &format!("{entry}/approve"),
            approve.clone(),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    assert_eq!(approved["state"], "approved");
    assert_eq!(approved["approvedHash"], HASH);
    let (_, again) = server
        .send(&caller, Method::POST, &format!("{entry}/approve"), approve)
        .await;
    assert_eq!(
        again, approved,
        "a second approval of the same version changes nothing"
    );

    let (status, handoff) = server
        .send(&caller, Method::GET, &format!("{entry}/handoff"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{handoff}");
    assert_eq!(
        handoff["manualLink"],
        "https://directory.example.com/submit"
    );
    assert_eq!(
        handoff["checklist"],
        json!(["Use the product's own words."])
    );
    assert_eq!(handoff["change"].get("checklist"), None);
    assert_eq!(
        handoff["steps"],
        json!([
            "Open https://directory.example.com/submit in the person's own browser and fill it in from the prepared entry and the profile.",
            "Let the person submit the form.",
            "Call record_submission_result with the listing or confirmation address.",
        ])
    );

    let result = format!("{entry}/result");
    let (status, refused) = server
        .send(
            &caller,
            Method::POST,
            &result,
            Some(json!({ "url": "http://directory.example.com/x" })),
        )
        .await;
    assert_eq!(
        (status, refused["message"].as_str()),
        (
            StatusCode::BAD_REQUEST,
            Some("Give the https address of the listing or of the confirmation page.")
        )
    );
    let confirmation = json!({ "url": "https://directory.example.com/submit" });
    let (status, recorded) = server
        .send(&caller, Method::POST, &result, Some(confirmation))
        .await;
    assert_eq!(status, StatusCode::OK, "{recorded}");
    assert_eq!(recorded["state"], "sent");
    assert_eq!(recorded["route"], "manual");
    assert_eq!(
        recorded["receipt"],
        json!({ "kind": "form", "url": "https://directory.example.com/submit" })
    );
    let listing = json!({ "url": "https://directory.example.com/tools/pg-bridge" });
    let (_, listed) = server
        .send(&caller, Method::POST, &result, Some(listing.clone()))
        .await;
    assert_eq!(
        listed["receipt"]["kind"], "listing",
        "the listing page replaces the confirmation"
    );
    let (_, same) = server
        .send(&caller, Method::POST, &result, Some(listing))
        .await;
    assert_eq!(same, listed, "the same address changes nothing");
    let elsewhere = json!({ "url": "https://elsewhere.example.com/pg-bridge" });
    let (status, refused) = server
        .send(&caller, Method::POST, &result, Some(elsewhere))
        .await;
    assert_eq!(
        (status, refused["message"].as_str()),
        (
            StatusCode::CONFLICT,
            Some(
                "This submission was already recorded at https://directory.example.com/tools/pg-bridge."
            )
        )
    );

    let (status, read) = server.send(&caller, Method::GET, &entry, None).await;
    assert_eq!(status, StatusCode::OK, "{read}");
    let kinds: Vec<&str> = read["events"]
        .as_array()
        .expect("events")
        .iter()
        .filter_map(|event| event["kind"].as_str())
        .collect();
    assert_eq!(kinds.len(), 3);
    assert!(kinds.contains(&"approved") && kinds.contains(&"sent") && kinds.contains(&"recorded"));
    let sent_event = read["events"]
        .as_array()
        .expect("events")
        .iter()
        .find(|event| event["kind"] == "sent")
        .expect("the sent event");
    assert_eq!(sent_event["detail"]["route"], "manual");
    assert_eq!(sent_event["detail"]["receipt"]["kind"], "form");

    let (_, after) = server
        .send(&caller, Method::GET, &format!("{entry}/handoff"), None)
        .await;
    assert_eq!(
        after["steps"],
        json!([]),
        "a sent entry gives nothing to send twice"
    );
    assert_eq!(after["manualLink"], Value::Null);
    assert_eq!(after["receipt"]["kind"], "listing");
    let (status, kept) = server
        .send(&caller, Method::POST, &format!("{entry}/withdraw"), None)
        .await;
    assert_eq!(
        (status, kept["message"].as_str()),
        (
            StatusCode::CONFLICT,
            Some(
                "This entry was already sent. Close it on the destination, and Pinler records it as closed at its next check."
            )
        )
    );

    let outsider = operator_of(&birch);
    let (status, _) = server.send(&outsider, Method::GET, &entry, None).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another workspace sees nothing"
    );
}

#[tokio::test]
async fn an_entry_is_skipped_withdrawn_and_refused_with_the_old_sentences() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let caller = operator_of(&acme);
    let project = server.project(&acme);
    let entries = format!("/v1/projects/{}/submissions", project.uuid());
    let (status, unknown) = server
        .send(&caller, Method::GET, &format!("{entries}?state=lost"), None)
        .await;
    assert_eq!(
        (status, unknown["message"].as_str()),
        (StatusCode::BAD_REQUEST, Some("Unknown submission state."))
    );
    let nowhere = format!("{entries}/{}", server.ids.next());
    let (status, missing) = server.send(&caller, Method::GET, &nowhere, None).await;
    assert_eq!(
        (status, missing["message"].as_str()),
        (StatusCode::NOT_FOUND, Some("Submission was not found."))
    );

    let problem = json!([{ "code": "missing-field", "message": "The profile has no website." }]);
    let blocked = server.draft(&acme, project, problem).await;
    let approve = Some(json!({ "contentHash": HASH }));
    let (status, refused) = server
        .send(
            &caller,
            Method::POST,
            &format!("{entries}/{blocked}/approve"),
            approve,
        )
        .await;
    assert_eq!(
        (status, refused["message"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("Solve the problems listed on the entry before approving it.")
        )
    );
    let (status, early) = server
        .send(
            &caller,
            Method::POST,
            &format!("{entries}/{blocked}/result"),
            Some(json!({ "url": "https://directory.example.com/tools/pg-bridge" })),
        )
        .await;
    assert_eq!(
        (status, early["message"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("Approve the entry before recording where it was sent.")
        )
    );

    let skip = format!("{entries}/{blocked}/skip");
    let (status, skipped) = server.send(&caller, Method::POST, &skip, None).await;
    assert_eq!(status, StatusCode::OK, "{skipped}");
    assert_eq!(skipped["state"], "skipped");
    let (_, again) = server.send(&caller, Method::POST, &skip, None).await;
    assert_eq!(again, skipped, "a skipped entry stays as it is");
    let (status, refused) = server
        .send(
            &caller,
            Method::POST,
            &format!("{entries}/{blocked}/withdraw"),
            None,
        )
        .await;
    assert_eq!(
        (status, refused["message"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("A skipped submission cannot be withdrawn.")
        )
    );
    let (_, read) = server
        .send(&caller, Method::GET, &format!("{entries}/{blocked}"), None)
        .await;
    assert_eq!(read["events"][0]["kind"], "skipped");
    assert_eq!(read["events"][0]["detail"], json!({ "from": "draft" }));

    let open = server.draft(&acme, project, json!([])).await;
    let withdraw = format!("{entries}/{open}/withdraw");
    let (status, withdrawn) = server.send(&caller, Method::POST, &withdraw, None).await;
    assert_eq!(status, StatusCode::OK, "{withdrawn}");
    assert_eq!(withdrawn["state"], "withdrawn");
    let (status, refused) = server
        .send(
            &caller,
            Method::POST,
            &format!("{entries}/{open}/skip"),
            None,
        )
        .await;
    assert_eq!(
        (status, refused["message"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("A withdrawn submission cannot be skipped.")
        )
    );
}
