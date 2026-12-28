// SPDX-License-Identifier: Apache-2.0
//! `/api/workspace`: the workspaces a person chooses from, and the choice, which stands in a cookie. The API says who is
//! a member; the door only asks it, for the account of the browser and nobody else.

use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::IntoResponse as _;
use axum::{Json, Router};
use ever_pinler_http::FromBrowser;
use serde_json::{Value, json};
use tower::ServiceExt as _;

use crate::support::{Answer, OWN, answer_of, door, folder, request};

const GONE: &str = "pinler_workspace=; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT";
const INES: &str = "user:0f6c2a9e-3b1d-4c55-9a77-2d1e8f4b6c10";
const OLGA: &str = "user:1a7d3b0f-4c2e-4d66-8b88-3e2f905c7d21";
const SESSION: &str = "pinler-id.session_token=a-session";
/// The API fails for this one.
const BROKEN: &str = "pinler-id.session_token=broken";

/// The three workspaces of Ines, her own first, as the API lists them.
fn listed() -> Value {
    json!([
        { "tenant": INES, "role": "owner", "ownerName": "Ines", "ownerEmail": "ines@example.test" },
        { "tenant": OLGA, "role": "viewer", "ownerName": null, "ownerEmail": "olga@example.test" },
        { "tenant": "acme-agency", "role": "editor", "ownerName": null, "ownerEmail": null },
    ])
}

/// The API, as far as these two questions go. It answers for the session `a-session` alone, and only when nothing but
/// that session came with the question.
async fn api(request: Request) -> axum::response::Response {
    let headers = request.headers();
    let is_alone = headers.get("cookie").is_some_and(|sent| sent == SESSION);
    let is_marked = request.extensions().get::<FromBrowser>().is_some();
    if headers.get("cookie").is_some_and(|sent| sent == BROKEN) {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if !is_alone || !is_marked {
        let problem = json!({ "message": "A valid project tenant credential is required." });
        return (StatusCode::UNAUTHORIZED, Json(problem)).into_response();
    }
    match (request.method().as_str(), request.uri().path()) {
        ("GET", "/v1/auth/session") => {
            let person = json!({ "userId": "0f6c2a9e", "tenant": INES });
            Json(person).into_response()
        }
        ("GET", "/v1/workspaces") => Json(listed()).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

fn app(name: &str) -> Router {
    let mut door = door(&folder(name));
    door.api = Router::new().fallback(api);
    door.into_router()
}

async fn list(app: &Router, cookies: &str) -> Answer {
    let asked = request("GET", "/api/workspace").header("cookie", cookies);
    let asked = asked.body(Body::empty()).expect("a request");
    answer_of(app.clone().oneshot(asked).await.expect("an answer")).await
}

async fn choose(app: &Router, (cookies, origin): (&str, &str), body: &str) -> Answer {
    let asked = request("POST", "/api/workspace").header("cookie", cookies);
    let body = Body::from(body.to_owned());
    let asked = asked.header("origin", origin).body(body);
    let answer = app.clone().oneshot(asked.expect("a request")).await;
    answer_of(answer.expect("an answer")).await
}

fn choice(tenant: &str) -> String {
    json!({ "tenant": tenant }).to_string()
}

#[tokio::test]
async fn a_person_reads_their_workspaces_and_works_in_their_own_first() {
    let app = app("workspaces-listed");
    let answer = list(&app, SESSION).await;
    let expected = json!({
        "userId": "0f6c2a9e",
        "current": INES,
        "workspaces": listed(),
        "cleared": false,
    });
    assert_eq!(answer.json(), expected);
    assert_eq!(answer.header("cache-control"), "no-store");
    assert_eq!(answer.header("set-cookie"), "");

    let chosen = format!("{SESSION}; pinler_workspace={}", OLGA.replace(':', "%3A"));
    let answer = list(&app, &chosen).await;
    let said = answer.json();
    assert_eq!(
        (&said["current"], &said["cleared"]),
        (&json!(OLGA), &json!(false))
    );
}

#[tokio::test]
async fn a_workspace_the_person_left_is_forgotten_with_the_list() {
    let app = app("workspaces-left");
    let answer = list(&app, &format!("{SESSION}; pinler_workspace=birch-agency")).await;
    let said = answer.json();
    assert_eq!(
        (&said["current"], &said["cleared"]),
        (&json!(INES), &json!(true))
    );
    assert_eq!(answer.header("set-cookie"), GONE);
}

#[tokio::test]
async fn a_choice_stands_in_a_cookie_no_script_can_read() {
    let app = app("workspaces-chosen");
    let answer = choose(&app, (SESSION, OWN), &choice(OLGA)).await;
    assert_eq!(answer.json(), json!({ "current": OLGA }));
    let kept = format!(
        "pinler_workspace={}; Path=/; Max-Age=15552000; HttpOnly; SameSite=Lax; Secure",
        OLGA.replace(':', "%3A")
    );
    assert_eq!(answer.header("set-cookie"), kept);

    let chosen = format!("{SESSION}; pinler_workspace=acme-agency");
    let answer = choose(&app, (&chosen, OWN), &choice(INES)).await;
    assert_eq!(answer.json(), json!({ "current": INES }));
    assert_eq!(
        answer.header("set-cookie"),
        GONE,
        "their own needs no cookie"
    );
}

#[tokio::test]
async fn nobody_chooses_a_workspace_they_are_not_in() {
    let app = app("workspaces-refused");
    let refused = choose(&app, (SESSION, OWN), &choice("birch-agency")).await;
    let sentence = "You are not a member of this workspace.";
    assert_eq!(refused.refusal(), (403, sentence.to_owned()));
    assert_eq!(refused.header("set-cookie"), "");

    let long = format!(
        "{{\"tenant\":\"acme-agency\",\"more\":\"{}\"}}",
        "x".repeat(1024)
    );
    let unread = [
        "",
        "[]",
        "{\"tenant\":7}",
        "{\"tenant\":\"Acme; Path=/\"}",
        long.as_str(),
    ];
    for body in unread {
        let refused = choose(&app, (SESSION, OWN), body).await;
        let sentence = "Choose one of your workspaces.";
        assert_eq!(refused.refusal(), (400, sentence.to_owned()), "{body}");
    }
    let refused = choose(&app, (SESSION, "https://other.example"), &choice(OLGA)).await;
    assert_eq!(
        refused.refusal(),
        (403, "Invalid request origin.".to_owned())
    );
}

#[tokio::test]
async fn a_key_or_nobody_has_no_workspaces_to_choose_from() {
    let app = app("workspaces-of-nobody");
    for cookies in [
        "",
        "pinler-id.session_token=",
        "pinler_session=a-sealed-key",
    ] {
        let sentence = "Sign in with your account to see your workspaces.";
        let refused = list(&app, cookies).await.refusal();
        assert_eq!(refused, (401, sentence.to_owned()), "{cookies}");
        let sentence = "Sign in with your account to switch workspaces.";
        let refused = choose(&app, (cookies, OWN), &choice(OLGA)).await.refusal();
        assert_eq!(refused, (401, sentence.to_owned()), "{cookies}");
    }
}

#[tokio::test]
async fn an_api_that_does_not_answer_chooses_nothing() {
    let app = app("workspaces-not-loaded");
    for (session, status, sentence) in [
        (
            BROKEN,
            502,
            "Your workspaces could not be loaded. Try again.",
        ),
        // The app shows its sign-in for a session that ended.
        (
            "pinler-id.session_token=ended",
            401,
            "Reconnect to your workspace.",
        ),
    ] {
        let cookies = format!("{session}; pinler_workspace=acme-agency");
        let listed = list(&app, &cookies).await;
        let chosen = choose(&app, (&cookies, OWN), &choice(OLGA)).await;
        for refused in [listed, chosen] {
            assert_eq!(refused.refusal(), (status, sentence.to_owned()));
            assert_eq!(refused.header("set-cookie"), "");
        }
    }
}
