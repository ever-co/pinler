// SPDX-License-Identifier: Apache-2.0
//! The guarded social report, account changes and spending limit, without any paid connection.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_auth::Grants;
use ever_pinler_core::id::{KeyId, PersonId};
use ever_pinler_core::principal::{Caller, Person, Principal, Role};
use ever_pinler_module_api::Module as _;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_test_utils::two_workspaces;
use ever_pinler_workspaces_api::KeyScope;
use serde_json::{Value, json};
use uuid::Uuid;

use super::tests::{SHOP_PROJECT, Server, answer_of, request, sample_server};
use crate::SiteDataModule;

fn person(role: Role) -> Principal {
    let [workspace, _] = two_workspaces();
    let caller = Caller::Account(Person {
        id: PersonId(Uuid::from_u128(15)),
        own_workspace: workspace.id,
        role,
    });
    Principal { workspace, caller }
}

fn key(scope: KeyScope) -> Principal {
    let [workspace, _] = two_workspaces();
    let caller = Caller::IntegrationKey {
        id: KeyId(Uuid::from_u128(16)),
        scopes: [scope.name()].into(),
    };
    Principal { workspace, caller }
}

async fn ask(
    server: &Server,
    principal: &Principal,
    project: Uuid,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let path = format!("/v1/projects/{project}/site-data/social{path}");
    let sent = request(method, &path, body.as_ref());
    let grants = Grants::new(KeyScope::declared(), SiteDataModule.permissions());
    let answer = server
        .host
        .send_guarded(&SiteDataModule, grants, Some(principal), sent);
    answer_of(answer.await).await
}

async fn change(server: &Server, path: &str, body: Option<Value>) -> (StatusCode, Value) {
    ask(
        server,
        &person(Role::Owner),
        server.project,
        Method::POST,
        path,
        body,
    )
    .await
}

async fn report(server: &Server, query: &str) -> Value {
    let (status, result) = ask(
        server,
        &person(Role::Owner),
        server.project,
        Method::GET,
        query,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{result}");
    result
}

fn example() -> Value {
    json!({"network":"x", "handle":"@EXAMPLE"})
}

#[tokio::test]
async fn social_accounts_survive_a_brand_change_and_can_be_stopped_and_restored() {
    let server = sample_server().await;
    let initial = report(&server, "").await;
    assert_eq!(initial["accounts"], json!([]));
    assert_eq!(initial["canManage"], true);
    assert_eq!(initial["connected"], false);
    assert_eq!(initial["dailyLimitMicros"], 0);
    let networks = initial["networks"].as_array().expect("networks");
    for name in [
        "x",
        "instagram",
        "tiktok",
        "youtube",
        "facebook",
        "linkedin",
    ] {
        let found = networks
            .iter()
            .find(|row| row["network"] == name)
            .expect("listed");
        assert!(found["dailyMicros"].as_u64().is_some_and(|cost| cost > 0));
    }
    let (status, added) = change(&server, "", Some(example())).await;
    assert_eq!(status, StatusCode::OK, "{added}");
    let id = added["id"].as_str().expect("account id");
    let profile_id = id.parse::<Uuid>().expect("a profile id");
    let active = || {
        server
            .host
            .jobs()
            .into_iter()
            .any(|job| job.kind.as_str() == "social-daily" && job.record == Some(profile_id))
    };
    assert!(active());
    let path = format!("/{id}");
    let (_, first) = server.send(Method::GET, "/social", None).await;
    assert_eq!(first["accounts"][0]["handle"], "example");
    assert_eq!(first["accounts"][0]["metrics"]["followers"], Value::Null);
    assert_eq!(first["accounts"][0]["metrics"]["posts"], Value::Null);
    assert_eq!(first["brands"][0]["previous"]["posts"], Value::Null);
    let (status, _) = change(&server, "", Some(example())).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let body = json!({"network":"x", "handle":"example", "competitor":"  Sample shop  "});
    let (status, changed) = change(&server, &path, Some(body)).await;
    assert_eq!((status, changed), (StatusCode::OK, added.clone()));
    let scoped = report(&server, &format!("?profileId={id}&network=x&days=7")).await;
    assert_eq!(scoped["accounts"][0]["competitor"], "Sample shop");
    assert_eq!(scoped["brands"][0]["label"], "Sample shop");
    let hidden = report(&server, "?network=tiktok").await;
    assert_eq!(hidden["accounts"], json!([]));
    let (status, missing) = change(&server, &format!("{path}/refresh"), None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(missing["code"], "no_account");
    let (status, _) = change(&server, &format!("{path}/remove"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!active(), "stopping withdraws the pending daily job");
    assert_eq!(report(&server, "").await["accounts"], json!([]));
    let (status, restored) = change(&server, "", Some(example())).await;
    assert!(active(), "restoring schedules collection again");
    assert_eq!((status, restored), (StatusCode::OK, added));
    assert_eq!(
        report(&server, "").await["accounts"][0]["competitor"],
        Value::Null
    );
}

#[tokio::test]
async fn a_different_handle_starts_fresh_and_another_project_cannot_change_it() {
    let server = sample_server().await;
    let owner = person(Role::Owner);
    let (_, first) = change(&server, "", Some(example())).await;
    let old = first["id"].as_str().expect("first id");
    let other = json!({"network":"linkedin", "handle":"in/sample"});
    let (status, changed) = change(&server, &format!("/{old}"), Some(other)).await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    let new = changed["id"].as_str().expect("next id");
    assert_ne!(old, new);
    let (_, shop) = ask(&server, &owner, SHOP_PROJECT, Method::GET, "", None).await;
    assert_eq!(shop["accounts"], json!([]));
    for (path, body) in [
        (format!("/{new}"), Some(example())),
        (format!("/{new}/remove"), None),
    ] {
        let (status, _) = ask(&server, &owner, SHOP_PROJECT, Method::POST, &path, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, _) = ask(&server, &owner, Uuid::nil(), Method::GET, "", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = change(&server, &format!("/{old}/remove"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let current = report(&server, "").await;
    let accounts = current["accounts"].as_array().expect("one active account");
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0]["id"], new);
    assert_eq!(accounts[0]["handle"], "in/sample");
}

#[tokio::test]
async fn readers_can_review_results_and_only_an_owner_can_grant_a_budget() {
    let server = sample_server().await;
    let project = server.project;
    let limit = || Some(json!({"dailyCents": 10}));
    for reader in [
        person(Role::Viewer),
        person(Role::Editor),
        key(KeyScope::Read),
    ] {
        let (status, result) = ask(&server, &reader, project, Method::GET, "", None).await;
        assert_eq!(status, StatusCode::OK, "{result}");
        assert_eq!(result["canManage"], false);
        let (status, _) = ask(&server, &reader, project, Method::POST, "", Some(example())).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = ask(&server, &reader, project, Method::POST, "/budget", limit()).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let writer = key(KeyScope::Research);
    let (status, _) = ask(&server, &writer, project, Method::POST, "", Some(example())).await;
    assert_eq!(status, StatusCode::OK);
    for principal in [&writer, &server.owner] {
        let (status, _) = ask(
            &server,
            principal,
            project,
            Method::POST,
            "/budget",
            limit(),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let (status, updated) = change(&server, "/budget", limit()).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["dailyLimitMicros"], 100_000);
    let (_, shop) = ask(&server, &writer, SHOP_PROJECT, Method::GET, "", None).await;
    assert_eq!(
        shop["dailyLimitMicros"], 100_000,
        "one allowance for the whole workspace"
    );
    let (status, _) = change(&server, "/budget", Some(json!({"dailyCents":0}))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(report(&server, "").await["dailyLimitMicros"], 0);
}

#[tokio::test]
async fn social_input_is_validated_before_any_collection() {
    let server = sample_server().await;
    for query in [
        "?days=0",
        "?days=91",
        "?limit=501",
        "?network=other",
        "?sort=other",
    ] {
        let (status, _) = server
            .send(Method::GET, &format!("/social{query}"), None)
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
    }
    for (path, body) in [
        ("", json!({"network":"x","handle":"@invalid handle"})),
        (
            "",
            json!({"network":"youtube","handle":"https://example.com/abc"}),
        ),
        (
            "",
            json!({"network":"x","handle":"abc","competitor":"x".repeat(101)}),
        ),
        ("/discover", json!({"website":"file:///home"})),
        ("/budget", json!({"dailyCents":10_001})),
    ] {
        let (status, _) = change(&server, path, Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{path}");
    }
    assert_eq!(server.host.jobs(), []);
    assert_eq!(report(&server, "").await["accounts"], json!([]));
}

#[tokio::test]
async fn discovery_offers_public_profiles_without_starting_collection() {
    let mut server = sample_server().await;
    let page = r#"<a href="https://x.com/Example">Updates</a>
        <meta name="twitter:site" content="@example">
        <a href="https://x.com/example/status/45">One post</a>"#;
    let exchange = json!({"exchanges": [{
        "name":"project home",
        "request":{"method":"GET", "url":"https://example.com/"},
        "answer":{"status":200, "text":page}
    }]});
    let web = Arc::new(Recorded::from_files(&[&exchange.to_string()]));
    server.host = server.host.outbound(web.clone());
    let site = json!({"website":"example.com"});
    let (status, found) = change(&server, "/discover", Some(site)).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(
        found["links"],
        json!([{
            "network":"x", "handle":"example", "url":"https://x.com/example"
        }])
    );
    let calls = web.asked();
    assert_eq!(calls.len(), 1);
    assert!(calls[0].options.web_ports_only);
    assert_eq!(calls[0].options.workspace, Some(server.owner.workspace.id));
    assert_eq!(server.host.jobs(), []);
    assert_eq!(report(&server, "").await["accounts"], json!([]));
}
