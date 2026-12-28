// SPDX-License-Identifier: Apache-2.0
//! `DELETE /api/session` ends any session: an account through the sign-out of the module that keeps accounts, a key
//! session here. The cookies of the door go only when the sign-out worked.

use axum::Router;
use axum::body::to_bytes;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::header::SET_COOKIE;
use axum::response::IntoResponse as _;
use ever_pinler_http::FromBrowser;
use serde_json::{Value, json};

use crate::support::{Answer, NOT_NOW, OWN, ask, door, folder, request};

const GONE: &str = "=; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT";
const SIGNED_OUT: &str = "pinler-id.session_token=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax";

/// A module that keeps accounts, as far as signing out goes: it says what reached it, and fails for the session
/// `broken`.
fn app(name: &str) -> Router {
    let mut door = door(&folder(name));
    door.api = Router::new().fallback(|request: Request| async move {
        let (parts, body) = request.into_parts();
        let body = to_bytes(body, 4096).await.expect("a body");
        let header = |name: &str| {
            let value = parts.headers.get(name);
            value.map(|value| value.to_str().expect("a text").to_owned())
        };
        let cookie = header("cookie").unwrap_or_default();
        let heard = json!({
            "method": parts.method.as_str(),
            "path": parts.uri.to_string(),
            "cookie": cookie,
            "origin": header("origin"),
            "type": header("content-type"),
            "agent": header("user-agent"),
            "browser": parts.extensions.get::<FromBrowser>().is_some(),
            "body": String::from_utf8(body.to_vec()).expect("a text"),
        });
        if cookie.contains("broken") {
            let problem = json!({ "message": "The sign-in service is unavailable.", "heard": heard });
            return (StatusCode::SERVICE_UNAVAILABLE, axum::Json(problem)).into_response();
        }
        let answer = json!({ "success": true, "url": "https://id.example.com/out", "redirect": false, "heard": heard });
        ([(SET_COOKIE, SIGNED_OUT)], axum::Json(answer)).into_response()
    });
    door.into_router()
}

async fn end(app: &Router, cookies: &str) -> Answer {
    let asked = request("DELETE", "/api/session")
        .header("origin", OWN)
        .header("user-agent", "a made-up browser")
        .header("cookie", cookies);
    ask(app, asked).await
}

fn cookies(answer: &Answer) -> Vec<String> {
    let all = answer.headers.get_all("set-cookie").iter();
    all.map(|one| one.to_str().expect("a text").to_owned())
        .collect()
}

#[tokio::test]
async fn an_account_is_signed_out_by_the_module_that_keeps_accounts() {
    let app = app("sign-out-account");
    let sent = "theme=dark; pinler-id.session_token=a-session; pinler_workspace=acme; \
                __Secure-pinler-id.session_token=another; pinler-id.dont_remember=true; pinler-idx=no";
    let ended = end(&app, sent).await;
    assert_eq!(ended.status, StatusCode::OK, "{}", ended.text);
    let answer = ended.json();
    assert_eq!(
        (&answer["success"], &answer["url"]),
        (&json!(true), &json!("https://id.example.com/out"))
    );
    let heard = &answer["heard"];
    let forwarded = "pinler-id.session_token=a-session; __Secure-pinler-id.session_token=another; \
                     pinler-id.dont_remember=true";
    let expected = json!({
        "method": "POST",
        "path": "/api/auth/sign-out",
        "cookie": forwarded,
        "origin": OWN,
        "type": "application/json",
        "agent": "a made-up browser",
        "browser": true,
        "body": "{\"callbackURL\":\"/\",\"disableRedirect\":true}",
    });
    assert_eq!(heard, &expected);
    assert_eq!(ended.header("cache-control"), "no-store");
    let mut gone = vec![SIGNED_OUT.to_owned()];
    gone.extend(["pinler_session", "pinler_workspace"].map(|name| format!("{name}{GONE}")));
    assert_eq!(cookies(&ended), gone);
}

#[tokio::test]
async fn a_sign_out_that_failed_leaves_every_cookie() {
    let app = app("sign-out-failed");
    let ended = end(
        &app,
        "pinler-id.session_token=broken; pinler_workspace=acme",
    )
    .await;
    assert_eq!(ended.status, StatusCode::SERVICE_UNAVAILABLE);
    let problem: Value = ended.json();
    assert_eq!(problem["message"], "The sign-in service is unavailable.");
    assert_eq!(cookies(&ended), [] as [String; 0]);
}

#[tokio::test]
async fn a_key_session_ends_here_without_asking_the_accounts() {
    let app = app("sign-out-key");
    for sent in [
        "pinler_session=a-sealed-key; pinler_workspace=acme",
        "pinler-id.session_token=",
        "",
    ] {
        let ended = end(&app, sent).await;
        assert_eq!(ended.text, "{\"connected\":false}", "{sent}");
        let gone = ["pinler_session", "pinler_workspace"].map(|name| format!("{name}{GONE}"));
        assert_eq!(cookies(&ended), gone, "{sent}");
    }
    let without = request("DELETE", "/api/session").header("origin", OWN);
    let ended = ask(&app, without).await;
    assert_eq!(ended.text, "{\"connected\":false}");
}

/// Somebody who reads that they are signed out while a copy of the cookie still works would not try again.
#[tokio::test]
async fn a_key_session_the_server_cannot_end_stays_in_the_browser() {
    let app = app("sign-out-key-not-now");
    for sent in [
        NOT_NOW.to_owned(),
        format!("pinler-id.session_token=a-session; {NOT_NOW}"),
    ] {
        let ended = end(&app, &sent).await;
        assert_eq!(ended.status, StatusCode::SERVICE_UNAVAILABLE, "{sent}");
        assert_eq!(ended.json()["message"], "Not now.", "{sent}");
        assert_eq!(cookies(&ended), [] as [String; 0], "{sent}");
    }
}
