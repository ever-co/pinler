// SPDX-License-Identifier: Apache-2.0
//! What somebody who calls the operations gets. Who may call them is declared, and the guard has tests of its own.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use ever_pinler_auth::Grants;
use ever_pinler_core::id::KeyId;
use ever_pinler_core::principal::{Caller, Principal, Workspace};
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_db::workspaces;
use ever_pinler_identity_api::Visitors;
use ever_pinler_identity_api::testing::{FakeIdentity, visitor};
use ever_pinler_mod_projects::ProjectsModule;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use ever_pinler_workspaces_api::KeyScope;
use serde_json::{Value, json};
use uuid::Uuid;

struct Server {
    database: TestDatabase,
    host: TestHost,
}

async fn server(identity: &FakeIdentity) -> Server {
    let database = TestDatabase::migrated(ProjectsModule.migrations()).await;
    let db = database.app().await;
    let host = TestHost::new(db).offer::<dyn Visitors>(Arc::new(identity.clone()));
    Server { database, host }
}

impl Server {
    async fn send(&self, caller: &Principal, request: Request<Body>) -> (StatusCode, Value) {
        let answer = self.host.send(&ProjectsModule, Some(caller), request).await;
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 100_000).await.expect("a body");
        (status, serde_json::from_slice(&body).expect("json"))
    }

    async fn get(&self, caller: &Principal, path: &str) -> (StatusCode, Value) {
        let request = Request::get(path).body(Body::empty());
        self.send(caller, request.expect("a request")).await
    }

    async fn make(&self, caller: &Principal, project: Value) -> (StatusCode, Value) {
        let request = Request::post("/v1/projects")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(project.to_string()));
        self.send(caller, request.expect("a request")).await
    }
}

/// An integration key of the workspace with this one scope.
fn key_of(workspace: &Workspace, scope: KeyScope) -> Principal {
    Principal {
        caller: Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(7)),
            scopes: BTreeSet::from([scope.name()]),
        },
        ..operator_of(workspace)
    }
}

fn local_owner_of(workspace: &Workspace) -> Principal {
    Principal {
        caller: Caller::LocalOwner,
        ..operator_of(workspace)
    }
}

#[tokio::test]
async fn a_project_is_made_listed_and_read() {
    let server = server(&FakeIdentity::new()).await;
    let [acme, birch] = two_workspaces();
    let [key, other] = [&acme, &birch].map(operator_of);
    let input = json!({ "name": " Acme Shop ", "domain": " Shop.Example.com " });
    let (status, made) = server.make(&key, input).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    let expected = json!({
        "id": made["id"],
        "name": "Acme Shop",
        "domain": "shop.example.com",
        "market": "US",
        "language": "en",
        "createdAt": made["createdAt"],
    });
    assert_eq!(made, expected);
    // Written as in the recorded case "a name and a domain, market and language by default" (G25, projects.json).
    assert_eq!(made["createdAt"], "2026-03-02T09:00:00.000Z");

    let (status, listed) = server.get(&key, "/v1/projects").await;
    assert_eq!((status, &listed), (StatusCode::OK, &json!([made])));
    let (_, rest) = server.get(&key, "/v1/projects?limit=1&offset=1").await;
    assert_eq!(rest, json!([]));
    let (_, theirs) = server.get(&other, "/v1/projects").await;
    assert_eq!(theirs, json!([]));

    let path = format!("/v1/projects/{}", made["id"].as_str().expect("an id"));
    let (status, read) = server.get(&key, &path).await;
    assert_eq!((status, &read), (StatusCode::OK, &made));
    let (status, refused) = server.get(&other, &path).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(refused["message"], "Project was not found.");
}

/// A part of the list is asked in plain digits, and each other value hears one of the two old sentences.
#[tokio::test]
async fn the_list_takes_its_page_in_plain_digits() {
    let server = server(&FakeIdentity::new()).await;
    let [acme, _] = two_workspaces();
    let key = operator_of(&acme);
    let invalid = [
        "limit=abc",
        "limit=1.5",
        "offset=-1",
        "limit=%201",
        "limit=",
    ];
    let outside = ["limit=0", "limit=201", "offset=2147483648"];
    let expected = [
        (invalid.as_slice(), "Invalid page parameter."),
        (
            outside.as_slice(),
            "Page parameter outside supported range.",
        ),
    ];
    for (queries, sentence) in expected {
        for query in queries {
            let path = format!("/v1/projects?{query}");
            let (status, refused) = server.get(&key, &path).await;
            let found = (status, refused["message"].as_str());
            assert_eq!(found, (StatusCode::BAD_REQUEST, Some(sentence)), "{query}");
        }
    }
    let widest = "/v1/projects?limit=200&offset=2147483647";
    let (status, listed) = server.get(&key, widest).await;
    assert_eq!((status, listed), (StatusCode::OK, json!([])));
}

/// The old cases "a research key on a read route" and "a research key makes a project" (G21, `tests/golden/auth/guard.json`).
#[tokio::test]
async fn a_research_key_reads_the_projects_and_makes_none() {
    let server = server(&FakeIdentity::new()).await;
    let [acme, _] = two_workspaces();
    let input = json!({ "name": "Shop", "domain": "shop.example.com" });
    let (_, made) = server.make(&operator_of(&acme), input.clone()).await;
    let path = format!("/v1/projects/{}", made["id"].as_str().expect("an id"));
    let grants = || Grants::new(KeyScope::declared(), Vec::new());
    let guarded = async |caller: &Principal, request: Request<Body>| {
        let host = &server.host;
        let answer = host.send_guarded(&ProjectsModule, grants(), Some(caller), request);
        let answer = answer.await;
        let status = answer.status();
        let body = to_bytes(answer.into_body(), 100_000).await.expect("a body");
        (
            status,
            serde_json::from_slice::<Value>(&body).expect("json"),
        )
    };
    let get = |path: &str| Request::get(path).body(Body::empty()).expect("a request");

    for scope in [KeyScope::Read, KeyScope::Research] {
        let key = key_of(&acme, scope);
        let (status, listed) = guarded(&key, get("/v1/projects")).await;
        assert_eq!(
            (status, &listed),
            (StatusCode::OK, &json!([made])),
            "{scope:?}"
        );
        let (status, read) = guarded(&key, get(&path)).await;
        assert_eq!((status, &read), (StatusCode::OK, &made), "{scope:?}");
        let request = Request::post("/v1/projects")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(input.to_string()));
        let (status, refused) = guarded(&key, request.expect("a request")).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{scope:?}");
        let sentence = "This integration key does not have access to this operation.";
        assert_eq!(refused["message"], sentence);
    }
}

#[tokio::test]
async fn only_a_browser_learns_the_name_for_the_model_settings() {
    let server = server(&FakeIdentity::new()).await;
    let [acme, _] = two_workspaces();
    let input = json!({ "name": "Shop", "domain": "shop.example.com" });
    let (_, made) = server.make(&operator_of(&acme), input).await;
    let path = format!("/v1/projects/{}", made["id"].as_str().expect("an id"));
    let (_, by_key) = server.get(&operator_of(&acme), &path).await;
    assert_eq!(by_key.get("workspaceRef"), None);
    let (_, in_browser) = server.get(&local_owner_of(&acme), &path).await;
    let reference = in_browser["workspaceRef"].as_str().expect("a reference");
    assert_eq!(reference.len(), 64);
    assert!(!in_browser.to_string().contains(acme.name.as_str()));
}

#[tokio::test]
async fn a_visitor_reads_why_there_is_no_fourth_project() {
    let identity = FakeIdentity::new();
    let server = server(&identity).await;
    let guest = visitor(1);
    identity.add_person(guest.clone());
    let db = server.database.app().await;
    let txn = db.plain_txn().await.expect("a transaction");
    let added = workspaces::add(&txn, &guest.own_workspace, TEST_NOW).await;
    assert!(added.expect("an answer"));
    txn.commit().await.expect("what was done is kept");

    let caller = local_owner_of(&guest.own_workspace);
    let input = |count| json!({ "name": format!("Site {count}"), "domain": "site.example.com" });
    for count in 1..=3 {
        let (status, made) = server.make(&caller, input(count)).await;
        assert_eq!(status, StatusCode::CREATED, "{made}");
    }
    let (status, refused) = server.make(&caller, input(4)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(refused["code"], "ACCOUNT_REQUIRED");
    assert_eq!(
        refused["message"],
        "Sign up to create more than 3 projects."
    );
}

#[tokio::test]
async fn a_project_without_a_site_is_refused() {
    let server = server(&FakeIdentity::new()).await;
    let [acme, _] = two_workspaces();
    let key = operator_of(&acme);
    for domain in ["localhost", "https://acme.example.com", "acme example com"] {
        let input = json!({ "name": "Acme", "domain": domain });
        let (status, refused) = server.make(&key, input).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{domain}: {refused}");
    }
    let (_, listed) = server.get(&key, "/v1/projects").await;
    assert_eq!(listed, json!([]));
}

/// A page of the app reaches the projects through the guard of the server, with the session of its browser, as the
/// list of projects did. Every operation of this module is open to a page (`tests/operations.rs`).
#[tokio::test]
async fn a_page_of_the_app_lists_the_projects() {
    let server = server(&FakeIdentity::new()).await;
    let [acme, _] = two_workspaces();
    let input = json!({ "name": "Shop", "domain": "shop.example.com" });
    let (_, made) = server.make(&operator_of(&acme), input).await;
    let asked = Request::get("/v1/projects").body(Body::empty());
    let grants = Grants::new(KeyScope::declared(), Vec::new());
    let caller = local_owner_of(&acme);
    let host = &server.host;
    let answer = host.send_from_page(
        &ProjectsModule,
        grants,
        Some(&caller),
        asked.expect("a request"),
    );
    let answer = answer.await;
    let status = answer.status();
    let body = to_bytes(answer.into_body(), 100_000).await.expect("a body");
    let listed: Value = serde_json::from_slice(&body).expect("json");
    assert_eq!((status, listed), (StatusCode::OK, json!([made])));
}

#[tokio::test]
async fn a_project_gets_another_name_and_keeps_its_site() {
    let server = server(&FakeIdentity::new()).await;
    let [acme, birch] = two_workspaces();
    let caller = operator_of(&acme);
    let input = json!({ "name": "Shop", "domain": "shop.example.com" });
    let (_, made) = server.make(&caller, input).await;
    let path = format!("/v1/projects/{}", made["id"].as_str().expect("an id"));
    let rename = async |caller: &Principal, body: Value| {
        let request = Request::patch(&path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()));
        server.send(caller, request.expect("a request")).await
    };
    let renamed = rename(&caller, json!({ "name": "  Harbor Shop " })).await;
    let answer = json!({ "name": "Harbor Shop", "before": "Shop" });
    assert_eq!(renamed, (StatusCode::OK, answer));
    for refused in [
        json!({ "name": "   " }),
        json!({ "name": "x".repeat(161) }),
        json!({ "name": "Shop", "domain": "other.example.com" }),
        json!({}),
    ] {
        let (status, _) = rename(&caller, refused.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    }
    let (status, _) = rename(&operator_of(&birch), json!({ "name": "Mine" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, now) = server.get(&caller, &path).await;
    assert_eq!(
        (&now["name"], &now["domain"]),
        (&json!("Harbor Shop"), &made["domain"])
    );
}

#[tokio::test]
async fn the_time_zone_of_a_project_is_a_name_the_list_has() {
    let server = server(&FakeIdentity::new()).await;
    let [acme, birch] = two_workspaces();
    let caller = operator_of(&acme);
    let input = json!({ "name": "Shop", "domain": "shop.example.com" });
    let (_, made) = server.make(&caller, input).await;
    let id = made["id"].as_str().expect("an id");
    let path = format!("/v1/projects/{id}/time-zone");
    let choose = async |caller: &Principal, body: Value| {
        let request = Request::put(&path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()));
        server.send(caller, request.expect("a request")).await
    };
    let utc = json!({ "timeZone": "UTC", "isChosen": false });
    assert_eq!(
        server.get(&caller, &path).await,
        (StatusCode::OK, utc.clone())
    );

    let kept = json!({ "timeZone": "Asia/Kolkata", "isChosen": true });
    let chosen = choose(&caller, json!({ "timeZone": "Asia/Calcutta" })).await;
    let answer = json!({ "timeZone": "Asia/Kolkata", "isChosen": true, "before": "UTC" });
    assert_eq!(chosen, (StatusCode::OK, answer), "the name it has today");
    for unknown in ["Europe/Berlinn", "+02:00", "Etc/GMT+5", "Berlin"] {
        let (status, refused) = choose(&caller, json!({ "timeZone": unknown })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{unknown}");
        assert_eq!(refused["errors"][0]["path"], "timeZone", "{unknown}");
        let sentence = "must be a time zone, such as Europe/Berlin";
        assert_eq!(refused["errors"][0]["message"], sentence, "{unknown}");
    }
    let (status, _) = choose(&caller, json!({})).await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "nothing is chosen by silence"
    );
    let (status, _) = choose(&operator_of(&birch), json!({ "timeZone": "UTC" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(server.get(&caller, &path).await, (StatusCode::OK, kept));
    let taken_back = choose(&caller, json!({ "timeZone": null })).await;
    let answer = json!({ "timeZone": "UTC", "isChosen": false, "before": "Asia/Kolkata" });
    assert_eq!(taken_back, (StatusCode::OK, answer));
    assert_eq!(server.get(&caller, &path).await, (StatusCode::OK, utc));
}
