// SPDX-License-Identifier: Apache-2.0
//! Who reads what, and who changes what.

use axum::http::StatusCode;
use ever_pinler_db::testing::{ROLES, Role};
use serde_json::{Value, json};

use crate::support::{RIGHT_KEY, start, start_as};

const READS: [&str; 4] = ["GET me", "GET modules", "GET plugins", "GET tools"];

fn changes() -> [(&'static str, Option<Value>); 5] {
    let off = json!({ "on": false });
    let token = json!({ "fields": { "token": RIGHT_KEY } });
    let settings = json!({ "settings": { "results": 30 } });
    [
        ("PATCH modules/reports", Some(off.clone())),
        ("PATCH plugins/example.search", Some(off)),
        ("PUT plugins/example.search/settings", Some(settings)),
        ("PATCH plugins/example.search/account", Some(token)),
        ("DELETE plugins/example.search/account", None),
    ]
}

#[tokio::test]
async fn owners_change_and_everybody_else_reads() {
    let running = start().await;
    for kind in ["local", "operator", "owner"] {
        let caller = format!("{kind} acme");
        for request in READS {
            running.done(&caller, request, None).await;
        }
        for (request, body) in changes() {
            running.done(&caller, request, body).await;
        }
    }
    let before = running.rows("host_audit", "id").await.len();
    for kind in ["editor", "viewer", "key"] {
        let caller = format!("{kind} acme");
        for request in READS {
            running.done(&caller, request, None).await;
        }
        for (request, body) in changes() {
            let (status, _) = running.send(&caller, request, body).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{caller}: {request}");
        }
    }
    assert_eq!(running.rows("host_audit", "id").await.len(), before);
}

#[tokio::test]
async fn me_names_every_kind_of_caller_the_guard_lets_in() {
    let running = start().await;
    let kinds = [
        ("local", "local_owner", json!("owner")),
        ("operator", "operator_key", Value::Null),
        ("owner", "account", json!("owner")),
        ("editor", "account", json!("editor")),
        ("viewer", "account", json!("viewer")),
        ("visitor", "visitor", json!("owner")),
        ("key", "integration_key", Value::Null),
        ("demo", "demo_role", Value::Null),
    ];
    for (kind, named, role) in kinds {
        let me = running.done(&format!("{kind} acme"), "GET me", None).await;
        let seen = (&me["caller"], &me["workspace"]["name"], &me["role"]);
        assert_eq!(seen, (&json!(named), &json!("acme"), &role), "{kind}");
    }
    let key = running.done("key acme", "GET me", None).await;
    assert_eq!(key["scopes"], json!(["read"]));
    let visitor = running.done("visitor acme", "GET me", None).await;
    assert!(visitor["expiresAt"].is_string(), "{visitor}");
    let (status, _) = running.send("link acme", "GET me", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_visitor_is_asked_to_sign_up() {
    let running = start().await;
    for request in ["GET me", "GET tools"] {
        running.done("visitor acme", request, None).await;
    }
    let lists = ["GET modules", "GET plugins"].map(|request| (request, None));
    for (request, body) in lists.into_iter().chain(changes()) {
        let (status, problem) = running.send("visitor acme", request, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{request}");
        assert_eq!(problem["code"], "ACCOUNT_REQUIRED");
        let sentence = "Sign up to set up modules and plugins.";
        assert_eq!(problem["message"], sentence);
    }
}

#[tokio::test]
async fn the_demo_shows_everything_and_keeps_it() {
    let running = start_as(Role::Runtime, true).await;
    for request in READS {
        running.done("demo acme", request, None).await;
    }
    for (request, body) in changes() {
        let (status, problem) = running.send("demo acme", request, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{request}");
        let sentence = problem["message"].as_str().expect("a sentence");
        assert!(sentence.starts_with("The demo"), "{sentence}");
    }
}

/// An address or a user name is the business of the owners.
#[tokio::test]
async fn only_an_owner_reads_what_an_owner_saved() {
    let running = start().await;
    let site = "https://search.example.com";
    let fields = json!({ "fields": { "site": site, "token": RIGHT_KEY } });
    let path = "PATCH plugins/example.search/account";
    running.done("owner acme", path, Some(fields)).await;
    running.work().await;
    let owner = running.one("owner acme", "plugins", "example.search").await;
    assert!(owner.to_string().contains(site));
    assert!(owner["check"]["message"].is_string());
    for kind in ["editor", "viewer", "key"] {
        let caller = format!("{kind} acme");
        let plugin = running.one(&caller, "plugins", "example.search").await;
        assert_eq!(plugin["configured"], true);
        let check = json!({ "state": "passed", "message": null });
        assert_eq!(plugin["check"], check);
        assert_eq!(plugin["settingsForm"], json!([]));
        assert_eq!(plugin["settings"], json!({}));
        assert_eq!(plugin["accountForm"], Value::Null);
        assert_eq!(plugin["account"], Value::Null);
    }
}

#[tokio::test]
async fn another_workspace_sees_and_changes_nothing() {
    const LISTS: [&str; 2] = ["GET plugins", "GET modules"];
    for role in ROLES {
        let running = start_as(role, false).await;
        let seen = async |caller: &str| {
            [
                running.done(caller, LISTS[0], None).await,
                running.done(caller, LISTS[1], None).await,
            ]
        };
        let before = seen("owner birch").await;
        for (request, body) in changes().into_iter().take(4) {
            running.done("owner acme", request, body).await;
        }
        running.work().await;
        assert_eq!(seen("owner birch").await, before);

        let ours = seen("owner acme").await;
        for (request, body) in changes() {
            running.done("owner birch", request, body).await;
        }
        running.work().await;
        assert_eq!(seen("owner acme").await, ours);
    }
}

#[tokio::test]
async fn a_body_with_another_member_is_refused() {
    let running = start().await;
    let body = Some(json!({ "on": false, "why": "x" }));
    let path = "PATCH modules/reports";
    let (status, problem) = running.send("owner acme", path, body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(problem["message"], "property why should not exist");
}

#[tokio::test]
async fn a_page_of_the_app_reaches_what_the_page_of_the_module_calls() {
    let running = start().await;
    let lists = ["GET modules", "GET plugins"].map(|request| (request, None));
    for (request, body) in lists.into_iter().chain(changes()) {
        let (status, answer) = running.page_sends("owner acme", request, body).await;
        assert_eq!(status, StatusCode::OK, "{request}: {answer}");
    }
}

#[tokio::test]
async fn a_page_of_the_app_does_not_reach_what_only_programs_call() {
    let running = start().await;
    for (caller, request) in [
        ("operator acme", "GET seams"),
        ("owner acme", "GET me"),
        ("owner acme", "GET tools"),
    ] {
        let (status, problem) = running.page_sends(caller, request, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{request}: {problem}");
        assert_eq!(problem["message"], "Unknown operation.", "{request}");
        running.done(caller, request, None).await;
    }
}
