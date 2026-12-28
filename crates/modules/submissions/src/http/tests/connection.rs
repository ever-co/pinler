// SPDX-License-Identifier: Apache-2.0
//! The GitHub account that sends the approved entries of a workspace, as the old test of the connection checks it.

use std::sync::Arc;

use axum::http::{Method, Request, StatusCode};
use ever_pinler_core::id::PersonId;
use ever_pinler_core::principal::{Caller, Person, Principal, Role};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};
use uuid::Uuid;

use super::links::person_of;
use super::parts::{MemoryParts, OpenVault};
use super::{Server, Setup, built};

const PATH: &str = "/v1/github-connection";

fn token(prefix: &str, letter: char) -> String {
    let rest: String = std::iter::repeat_n(letter, 36).collect();
    format!("{prefix}{rest}")
}

async fn with_parts() -> (Server, Arc<MemoryParts>) {
    let parts = Arc::new(MemoryParts::default());
    let setup = Setup {
        parts: Some(parts.clone()),
        vault: Some(Arc::new(OpenVault)),
        ..Setup::default()
    };
    (built(setup).await, parts)
}

async fn put(server: &Server, caller: &Principal, token: &str) -> (StatusCode, Value) {
    let body = json!({ "token": token });
    server.send(caller, Method::PUT, PATH, Some(body)).await
}

fn message(answer: &(StatusCode, Value)) -> (StatusCode, Option<&str>) {
    (answer.0, answer.1["message"].as_str())
}

#[tokio::test]
async fn a_workspace_connects_one_github_account_with_a_classic_token_and_never_shows_it_again() {
    let (server, parts) = with_parts().await;
    let [acme, birch] = two_workspaces();
    let owner = operator_of(&acme);
    let good = token("ghp_", 'a');
    let read_only = token("ghp_", 'b');
    let expired = token("ghp_", 'c');

    let (status, nothing) = server.send(&owner, Method::GET, PATH, None).await;
    assert_eq!(status, StatusCode::OK);
    let empty = json!({ "connected": false, "login": null, "connectedAt": null, "storageAvailable": true, "sendingOff": null });
    assert_eq!(nothing, empty);
    let (status, _) = put(&server, &owner, "not a token at all").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let fine_grained = put(&server, &owner, &format!("github_pat_{}", "d".repeat(40))).await;
    let sentence = "A fine-grained token cannot open pull requests on lists you do not belong to. Create a classic token with the public_repo scope.";
    assert_eq!(
        message(&fine_grained),
        (StatusCode::BAD_REQUEST, Some(sentence))
    );
    let unknown = put(&server, &owner, &token("xyz_", 'e')).await;
    let sentence = "Paste a classic GitHub token with the public_repo scope.";
    assert_eq!(message(&unknown), (StatusCode::BAD_REQUEST, Some(sentence)));
    server.source.identify_as(None);
    let refused = put(&server, &owner, &expired).await;
    let sentence = "GitHub refused this token. Check that it was copied whole and has not expired.";
    assert_eq!(message(&refused), (StatusCode::BAD_REQUEST, Some(sentence)));
    server.source.identify_as(Some(("maker", &["read:user"])));
    let cannot_send = put(&server, &owner, &read_only).await;
    let sentence = "This token cannot open pull requests. Give it the public_repo scope.";
    assert_eq!(
        message(&cannot_send),
        (StatusCode::BAD_REQUEST, Some(sentence))
    );
    let asked = server.source.asked();
    assert_eq!(
        asked,
        ["identify", "identify"],
        "only well-formed classic tokens reach GitHub"
    );
    assert!(
        parts.saved(acme.id).is_empty(),
        "a refused token is never kept"
    );

    server
        .source
        .identify_as(Some(("maker", &["public_repo", "read:user"])));
    let (status, connected) = put(&server, &owner, &good).await;
    assert_eq!(status, StatusCode::OK, "{connected}");
    assert_eq!(connected["connected"], true);
    assert_eq!(connected["login"], "maker");
    assert_eq!(connected["connectedAt"], "2026-03-02T09:00:00.000Z");
    assert!(!connected.to_string().contains(&good));
    let (_, read) = server.send(&owner, Method::GET, PATH, None).await;
    assert_eq!(read, connected);
    let saved = parts.saved(acme.id);
    assert_eq!(
        saved.get("token"),
        Some(&good),
        "the token is kept with the account of the plugin"
    );
    assert_eq!(saved.get("login").map(String::as_str), Some("maker"));
    let (_, other) = server
        .send(&operator_of(&birch), Method::GET, PATH, None)
        .await;
    assert_eq!(other["connected"], false);

    let (_, again) = put(&server, &owner, &good).await;
    assert_eq!(again["login"], "maker");
    let (status, disconnected) = server.send(&owner, Method::DELETE, PATH, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(disconnected, empty);
    let (_, read) = server.send(&owner, Method::GET, PATH, None).await;
    assert_eq!(read["connected"], false);
    assert!(parts.saved(acme.id).is_empty());
    let (status, twice) = server.send(&owner, Method::DELETE, PATH, None).await;
    assert_eq!((status, twice), (StatusCode::OK, empty));
}

#[tokio::test]
async fn a_token_github_refuses_keeps_the_account_that_works() {
    let (server, parts) = with_parts().await;
    let [acme, _] = two_workspaces();
    let owner = operator_of(&acme);
    let good = token("ghp_", 'a');
    server.source.identify_as(Some(("maker", &["repo"])));
    let (status, _) = put(&server, &owner, &good).await;
    assert_eq!(status, StatusCode::OK);

    server.source.identify_as(None);
    let refused = put(&server, &owner, &token("gho_", 'f')).await;
    assert_eq!(refused.0, StatusCode::BAD_REQUEST);
    server.source.identify_as(Some(("maker", &["repo"])));
    server.source.set_reachable(false);
    let away = put(&server, &owner, &token("ghp_", 'g')).await;
    let sentence = "GitHub could not be reached. Try again later.";
    assert_eq!(message(&away), (StatusCode::BAD_GATEWAY, Some(sentence)));
    assert_eq!(parts.saved(acme.id).get("token"), Some(&good));
    let (_, read) = server.send(&owner, Method::GET, PATH, None).await;
    assert_eq!(
        (read["connected"].clone(), read["login"].clone()),
        (json!(true), json!("maker"))
    );
}

#[tokio::test]
async fn only_an_owner_connects_and_every_member_reads() {
    let (server, parts) = with_parts().await;
    let [acme, _] = two_workspaces();
    let good = token("ghp_", 'a');
    server.source.identify_as(Some(("maker", &["public_repo"])));
    for role in [Role::Editor, Role::Viewer] {
        let member = person_of(&acme, role);
        for method in [Method::PUT, Method::DELETE] {
            let request = Request::builder().method(method.clone()).uri(PATH);
            let body = json!({ "token": good });
            let (status, _) = server.send_built(&member, request, Some(body), true).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{role:?} {method}");
        }
        let request = Request::builder().method(Method::GET).uri(PATH);
        let (status, _) = server.send_built(&member, request, None, true).await;
        assert_eq!(status, StatusCode::OK, "{role:?} reads");
    }
    let visitor = Principal {
        workspace: acme.clone(),
        caller: Caller::Visitor {
            person: Person {
                id: PersonId(Uuid::from_u128(6)),
                own_workspace: acme.id,
                role: Role::Owner,
            },
            expires_at: None,
        },
    };
    let request = Request::builder().method(Method::PUT).uri(PATH);
    let body = json!({ "token": good });
    let refused = server.send_built(&visitor, request, Some(body), true).await;
    let sentence = "Sign up to connect a provider.";
    assert_eq!(message(&refused), (StatusCode::FORBIDDEN, Some(sentence)));
    assert!(parts.saved(acme.id).is_empty());
    assert!(
        server.source.asked().is_empty(),
        "nobody else reaches GitHub"
    );
}
