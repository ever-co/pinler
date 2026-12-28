// SPDX-License-Identifier: Apache-2.0
//! A workspace opened with a pasted key: the checks in their order, the lookup of the key, and the cookies.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::request::Parts;
use ever_pinler_auth::settings::WebSessionKey;
use ever_pinler_auth::{
    CredentialProvider, Grants, Guard, GuardParts, KeySessionSeal, NoAccounts, no_credential,
};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Caller, Principal, Workspace, WorkspaceKind};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::secret::Secret;
use ever_pinler_http::{AllOn, ClientAddress, OtherOrigins, RateClass, RateLimits};
use ever_pinler_web::{BootSources, FrontDoor, KeySessions};
use serde_json::json;
use time::macros::datetime;
use time::{Duration, OffsetDateTime};
use tower::ServiceExt as _;
use uuid::Uuid;

use crate::support::{Answer, OWN, door, folder};

const NOW: OffsetDateTime = datetime!(2026-12-21 10:00 UTC);
const OTHER: &str = "https://www.example.com";
/// A key that opens the workspace acme.
const WORKS: &str = "a-key-of-the-workspace-acme-that-works";
/// A key nobody knows.
const UNKNOWN: &str = "a-key-of-the-workspace-acme-that-is-gone";
/// A key of the demo, on a server whose demo is off.
const FORBIDDEN: &str = "a-key-of-a-role-of-the-demo-that-is-off";
const INVALID: &str = "Enter a valid workspace access key.";
const UNAVAILABLE: &str = "The research API is unavailable.";

/// Knows the keys above, as the guard knows keys: by the header a program sends. Any other key finds its store broken.
struct Keys;

#[async_trait]
impl CredentialProvider for Keys {
    async fn resolve(
        &self,
        parts: &Parts,
        _: &CredentialNeed,
    ) -> Result<Option<Principal>, Problem> {
        assert!(
            !parts.headers.contains_key("cookie"),
            "the cookies of the browser stay behind"
        );
        let sent = parts.headers.get("authorization");
        let sent = sent
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        match sent.strip_prefix("Bearer ") {
            Some(WORKS) => Ok(Some(Principal {
                workspace: Workspace {
                    id: WorkspaceId(Uuid::from_u128(1)),
                    name: WorkspaceName::from_static("acme"),
                    kind: WorkspaceKind::Team,
                },
                caller: Caller::OperatorKey,
            })),
            Some(UNKNOWN) => Err(no_credential()),
            Some(FORBIDDEN) => Err(Problem::forbidden("demo_unavailable", "The demo is off.")),
            _ => Err(Problem::unavailable("database", "Not now.")),
        }
    }
}

fn seal() -> Arc<KeySessionSeal> {
    let key = WebSessionKey::Configured(Secret::new("a-made-up-secret-of-web-sessions-for-tests"));
    Arc::new(KeySessionSeal::new(&key).expect("a seal"))
}

/// The guard of an API that lets one network try five keys a minute.
fn guard() -> Guard {
    let guessing = "5/60".parse().expect("a limit");
    let limits = HashMap::from([(RateClass::Attempt, guessing)]);
    Guard::new(GuardParts {
        provider: Arc::new(NoAccounts),
        grants: Grants::default(),
        switches: Arc::new(AllOn),
        limits: RateLimits::new(limits, Arc::new(FixedClock::at(NOW))),
        origins: OtherOrigins::default(),
        demo: false,
        body_bytes: 1024,
    })
}

fn app(name: &str, seal: Option<&Arc<KeySessionSeal>>) -> Router {
    let sessions = seal.map(|seal| KeySessions {
        seal: seal.clone(),
        clock: Arc::new(FixedClock::at(NOW)),
        guard: guard(),
        demo: Vec::new(),
    });
    let base = door(&folder(name));
    let boot = BootSources {
        credentials: Arc::new(Keys),
        ..base.boot
    };
    let door = FrontDoor {
        boot,
        key_sessions: sessions,
        ..base
    };
    door.into_router()
}

async fn open(app: &Router, origin: &str, body: String) -> Answer {
    open_from(app, None, origin, body).await
}

async fn open_from(
    app: &Router,
    address: Option<ClientAddress>,
    origin: &str,
    body: String,
) -> Answer {
    let request = Request::post("/api/session")
        .header("origin", origin)
        .header(
            "cookie",
            "pinler-id.session_token=an-account-of-this-browser",
        )
        .header("content-type", "application/json");
    let mut request = request.body(Body::from(body)).expect("a request");
    if let Some(address) = address {
        request.extensions_mut().insert(address);
    }
    let answer = app.clone().oneshot(request).await.expect("an answer");
    let (parts, body) = answer.into_parts();
    let body = to_bytes(body, 65_536).await.expect("a body");
    Answer {
        status: parts.status,
        headers: parts.headers,
        text: String::from_utf8(body.to_vec()).expect("a text"),
    }
}

fn pasted(key: &str) -> String {
    json!({ "token": key }).to_string()
}

fn cookies(answer: &Answer) -> Vec<String> {
    let all = answer.headers.get_all("set-cookie").iter();
    all.map(|one| one.to_str().expect("a text").to_owned())
        .collect()
}

#[tokio::test]
async fn a_pasted_key_opens_its_workspace_for_eight_hours_and_the_account_goes() {
    let seal = seal();
    let app = app("key-session-opens", Some(&seal));
    let opened = open(&app, OWN, pasted(WORKS)).await;
    assert_eq!(opened.status, StatusCode::OK);
    assert_eq!(opened.text, "{\"connected\":true}");
    assert_eq!(opened.header("cache-control"), "no-store");
    let cookies = cookies(&opened);
    let gone = "=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax";
    let forgotten = "pinler_workspace=; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT";
    assert_eq!(
        cookies[..3],
        [
            format!("__Secure-pinler-id.session_token{gone}; Secure"),
            format!("pinler-id.session_token{gone}"),
            forgotten.to_owned(),
        ]
    );
    let (pair, rest) = cookies[3].split_once("; ").expect("attributes");
    assert_eq!(
        rest,
        "Path=/; Max-Age=28800; HttpOnly; SameSite=Lax; Secure"
    );
    let sealed = pair.strip_prefix("pinler_session=").expect("a key session");
    let key = seal.open(sealed, NOW + Duration::hours(8) - Duration::seconds(1));
    assert_eq!(
        key.map(|session| session.key.reveal().to_owned())
            .as_deref(),
        Some(WORKS)
    );
    assert!(seal.open(sealed, NOW + Duration::hours(8)).is_none());
}

#[tokio::test]
async fn a_key_from_another_page_or_in_a_long_body_is_not_read() {
    let app = app("key-session-refused", Some(&seal()));
    let elsewhere = open(&app, OTHER, pasted(WORKS)).await;
    assert_eq!(
        elsewhere.refusal(),
        (403, "Invalid request origin.".to_owned())
    );
    assert_eq!(cookies(&elsewhere), [] as [String; 0]);

    let long = format!(
        "{{\"token\":\"{WORKS}\",\"more\":\"{}\"}}",
        "x".repeat(4096)
    );
    let refused = open(&app, OWN, long).await;
    assert_eq!(
        refused.refusal(),
        (413, "Sign-in request too large.".to_owned())
    );
}

#[tokio::test]
async fn only_a_key_of_32_to_512_characters_on_one_line_is_tried() {
    let app = app("key-session-shapes", Some(&seal()));
    let wrong = [
        "not a document".to_owned(),
        "[]".to_owned(),
        json!({ "token": 5 }).to_string(),
        pasted(&"k".repeat(31)),
        pasted(&"k".repeat(513)),
        pasted(&format!("{WORKS}\r\nmore")),
        pasted(&format!("{WORKS}\nmore")),
    ];
    for body in wrong {
        let refused = open(&app, OWN, body.clone()).await;
        assert_eq!(refused.refusal(), (400, INVALID.to_owned()), "{body}");
    }
    for length in [32, 512] {
        let tried = open(&app, OWN, pasted(&"k".repeat(length))).await;
        assert_eq!(tried.refusal(), (503, UNAVAILABLE.to_owned()));
    }
}

#[tokio::test]
async fn the_api_decides_whether_a_key_opens_a_workspace() {
    let app = app("key-session-checked", Some(&seal()));
    let rejected = (401, "This access key was rejected.".to_owned());
    for key in [UNKNOWN, FORBIDDEN] {
        let refused = open(&app, OWN, pasted(key)).await;
        assert_eq!(refused.refusal(), rejected);
        assert_eq!(cookies(&refused), [] as [String; 0]);
    }
    let broken = open(&app, OWN, pasted("a-key-the-api-cannot-look-up-right-now")).await;
    assert_eq!(broken.refusal(), (503, UNAVAILABLE.to_owned()));
}

#[tokio::test]
async fn a_key_no_header_can_carry_opens_nothing() {
    let app = app("key-session-unreadable", Some(&seal()));
    let refused = open(&app, OWN, pasted(&format!("{WORKS}\u{1}"))).await;
    let sentence = "Unable to open the workspace. Check the web and API configuration.";
    assert_eq!(refused.refusal(), (503, sentence.to_owned()));
    assert_eq!(cookies(&refused), [] as [String; 0]);
}

#[tokio::test]
async fn where_nobody_signs_in_with_a_key_there_is_no_such_address() {
    let app = app("key-session-none", None);
    let asked = open(&app, OWN, pasted(WORKS)).await;
    assert_eq!(asked.status, StatusCode::NOT_FOUND);
    assert_eq!(cookies(&asked), [] as [String; 0]);
}

#[tokio::test]
async fn a_network_that_tries_many_keys_waits_before_its_next_key_is_looked_up() {
    let app = app("key-session-guessed", Some(&seal()));
    let guessing = Some(ClientAddress(IpAddr::from([198, 51, 100, 7])));
    for _ in 0..5 {
        let refused = open_from(&app, guessing, OWN, pasted(UNKNOWN)).await;
        assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
    }
    let waits = open_from(&app, guessing, OWN, pasted(WORKS)).await;
    let sentence = "Too many requests. Try again in 60 seconds.";
    assert_eq!(waits.refusal(), (429, sentence.to_owned()));
    assert_eq!(waits.header("retry-after"), "60");
    assert_eq!(cookies(&waits), [] as [String; 0]);
    let shapeless = open_from(&app, guessing, OWN, pasted("too short")).await;
    assert_eq!(
        shapeless.refusal(),
        (400, INVALID.to_owned()),
        "no key, no try"
    );

    let elsewhere = Some(ClientAddress(IpAddr::from([203, 0, 113, 9])));
    let opened = open_from(&app, elsewhere, OWN, pasted(WORKS)).await;
    assert_eq!(opened.status, StatusCode::OK, "{}", opened.text);
}
