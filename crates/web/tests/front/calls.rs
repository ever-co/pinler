// SPDX-License-Identifier: Apache-2.0
//! What the scripts of the app call below `/api/`.

use std::collections::HashMap;
use std::sync::Arc;

use axum::Router;
use axum::extract::{RawQuery, Request};
use axum::http::header::CACHE_CONTROL;
use axum::response::IntoResponse as _;
use ever_pinler_auth::{Grants, Guard, GuardParts, NoAccounts};
use ever_pinler_core::access::{AccessRule, CredentialNeed};
use ever_pinler_core::clock::SystemClock;
use ever_pinler_http::{
    AllOn, FromBrowser, ModuleRouter, OperationPolicy, Operations, OtherOrigins, RateLimits, routes,
};
use ever_pinler_plugin_api::tool::ToolPolicy;

use crate::support::{OWN, ask, door, folder, get, request};

const OTHER: &str = "https://www.example.com";

/// Declared below `/api/` by the API itself, as the sign-in of accounts is.
#[utoipa::path(post, path = "/api/auth/sign-in/email", operation_id = "signIn")]
async fn sign_in() {}

#[utoipa::path(get, path = "/api/auth/reset/{token}", operation_id = "openReset")]
async fn open_reset() {}

#[utoipa::path(delete, path = "/api/session", operation_id = "endSession")]
async fn end_session() {}

/// An API that says what reached it.
fn app(name: &str) -> Router {
    answering(name, Operations::default())
}

fn answering(name: &str, operations: Operations) -> Router {
    let mut door = door(&folder(name));
    door.operations = operations;
    door.api = Router::new().fallback(|request: Request| async move {
        let headers = request.headers();
        let sent = |name: &str| headers.contains_key(name);
        let marked = request.extensions().get::<FromBrowser>().is_some();
        let heard = format!(
            "{} {} cookie {} key {} workspace {} browser {marked}",
            request.method(),
            request.uri(),
            sent("cookie"),
            sent("authorization"),
            sent("x-pinler-workspace"),
        );
        ([(CACHE_CONTROL, "public, max-age=300")], heard).into_response()
    });
    door.into_router()
}

/// The operations of an API that has its own addresses below `/api/`.
fn declared_below_the_api() -> Operations {
    let policy = || OperationPolicy::new(AccessRule::anyone(), ToolPolicy::exempt("a test"));
    let router = ModuleRouter::<()>::new()
        .route(routes!(sign_in), policy())
        .route(routes!(open_reset), policy())
        .route(routes!(end_session), policy());
    let (_, document, problems) = router.into_parts();
    assert_eq!(problems, Vec::<String>::new());
    Operations::of(&document, None)
}

#[tokio::test]
async fn a_call_reaches_the_api_with_the_cookie_and_nothing_a_program_would_send() {
    let app = app("forwarded");
    let asked = request("PATCH", "/api/v1/runs/7?limit=5&q=a%20b")
        .header("cookie", "session=owner")
        .header("authorization", "Bearer x")
        .header("x-pinler-workspace", "acme");
    let answer = ask(&app, asked).await;
    let heard =
        "PATCH /v1/runs/7?limit=5&q=a%20b cookie true key false workspace false browser true";
    assert_eq!(answer.text, heard);
    assert_eq!(answer.header("cache-control"), "no-store");
}

#[tokio::test]
async fn a_path_the_api_declares_below_the_api_reaches_it_as_it_is() {
    let app = answering("declared", declared_below_the_api());
    let asked = request("POST", "/api/auth/sign-in/email")
        .header("cookie", "session=visitor")
        .header("authorization", "Bearer x");
    let answer = ask(&app, asked).await;
    let heard = "POST /api/auth/sign-in/email cookie true key false workspace false browser true";
    assert_eq!(answer.text, heard);
    assert_eq!(answer.header("cache-control"), "no-store");

    let opened = get(&app, "/api/auth/reset/a-token?next=%2F").await;
    let heard =
        "GET /api/auth/reset/a-token?next=%2F cookie false key false workspace false browser true";
    assert_eq!(opened.text, heard);
    let ended = ask(&app, request("DELETE", "/api/session")).await;
    assert!(
        ended.text.starts_with("DELETE /api/session "),
        "{}",
        ended.text
    );
    let refused = get(&app, "/api/auth/sign-in/email").await.refusal();
    assert_eq!(
        refused,
        (404, "Unknown operation.".to_owned()),
        "another method"
    );
    let moved = get(&app, "/api/v1/runs").await;
    assert!(moved.text.starts_with("GET /v1/runs "), "{}", moved.text);
}

/// Where an outside account sends a person back after they signed in there. It reads no query of its own.
#[utoipa::path(get, path = "/api/auth/callback/{provider}", operation_id = "comeBack")]
async fn come_back(RawQuery(query): RawQuery) -> String {
    query.unwrap_or_default()
}

/// The door before the API with its real guard, which reads what the API declares.
fn guarded(name: &str) -> Router {
    let rule = AccessRule::anyone().credential(CredentialNeed::None);
    let policy = OperationPolicy::new(rule.browser_too(), ToolPolicy::exempt("a test"));
    let router = ModuleRouter::<()>::new().route(routes!(come_back), policy);
    let (router, document, problems) = router.into_parts();
    assert_eq!(problems, Vec::<String>::new());
    let operations = Operations::of(&document, None);
    let guard = Guard::new(GuardParts {
        provider: Arc::new(NoAccounts),
        grants: Grants::default(),
        switches: Arc::new(AllOn),
        limits: RateLimits::new(HashMap::new(), Arc::new(SystemClock)),
        origins: OtherOrigins::default(),
        demo: false,
        body_bytes: 1024,
    });
    let mut door = door(&folder(name));
    door.api = guard.around(router, operations.clone());
    door.operations = operations;
    door.into_router()
}

#[tokio::test]
async fn a_person_sent_back_by_an_outside_account_brings_its_whole_query() {
    let app = guarded("come-back");
    let sent = "code=a-code&state=a%20state&iss=https%3A%2F%2Fid.example.com";
    let answer = get(&app, &format!("/api/auth/callback/example?{sent}")).await;
    assert_eq!(answer.status.as_u16(), 200, "{}", answer.text);
    assert_eq!(answer.text, sent);
}

#[tokio::test]
async fn only_operations_are_reached_below_the_api() {
    let app = app("unknown");
    for path in [
        "/api",
        "/api/",
        "/api/v1",
        "/api/v2/runs",
        "/api/openapi.yaml",
        "/api//v1/runs",
    ] {
        let refused = get(&app, path).await;
        assert_eq!(
            refused.refusal(),
            (404, "Unknown operation.".to_owned()),
            "{path}"
        );
    }
}

#[tokio::test]
async fn signing_out_clears_the_session_and_the_chosen_workspace() {
    let app = app("sign-out");
    let end = |origin| request("DELETE", "/api/session").header("origin", origin);
    let refused = ask(&app, end(OTHER)).await;
    assert_eq!(
        refused.refusal(),
        (403, "Invalid request origin.".to_owned())
    );
    assert!(!refused.headers.contains_key("set-cookie"));

    let ended = ask(&app, end(OWN)).await;
    assert_eq!(ended.text, "{\"connected\":false}");
    let cookies = ended.headers.get_all("set-cookie").iter();
    let cookies: Vec<&str> = cookies.map(|one| one.to_str().expect("a text")).collect();
    let gone = "=; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT";
    assert_eq!(
        cookies,
        ["pinler_session", "pinler_workspace"].map(|name| format!("{name}{gone}"))
    );
}

#[tokio::test]
async fn without_accounts_there_is_no_workspace_to_choose() {
    let app = app("workspaces");
    let list = get(&app, "/api/workspace").await.refusal();
    let sentence = "Sign in with your account to see your workspaces.";
    assert_eq!(list, (401, sentence.to_owned()));
    let choose = |origin| request("POST", "/api/workspace").header("origin", origin);
    let refused = ask(&app, choose(OTHER)).await.refusal();
    assert_eq!(refused, (403, "Invalid request origin.".to_owned()));
    let refused = ask(&app, choose(OWN)).await.refusal();
    let sentence = "Sign in with your account to switch workspaces.";
    assert_eq!(refused, (401, sentence.to_owned()));
}
