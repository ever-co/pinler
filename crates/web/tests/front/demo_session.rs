// SPDX-License-Identifier: Apache-2.0
//! A role of the public demo opened with one click: the checks in the order of the old web app, and a key that only
//! ever reaches the browser sealed.

use std::collections::HashMap;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::StatusCode;
use axum::http::request::Parts;
use ever_pinler_auth::settings::WebSessionKey;
use ever_pinler_auth::{CredentialProvider, Grants, Guard, GuardParts, KeySessionSeal, NoAccounts};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Caller, Principal, Workspace, WorkspaceKind};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::secret::Secret;
use ever_pinler_http::{AllOn, OtherOrigins, RateLimits};
use ever_pinler_web::{BootSources, DemoKey, FrontDoor, KeySessions};
use serde_json::json;
use time::OffsetDateTime;
use time::macros::datetime;
use tower::ServiceExt as _;
use uuid::Uuid;

use crate::support::{Answer, OWN, door, folder};

const NOW: OffsetDateTime = datetime!(2026-12-21 10:00 UTC);
const OTHER: &str = "https://www.example.com";
/// The made-up key of the role founder, which the guard knows.
const FOUNDER: &str = "a-made-up-key-of-the-demo-role-founder";
/// The made-up key of a role whose lookup fails.
const BROKEN: &str = "a-made-up-key-of-a-role-the-store-cannot-find";
const UNAVAILABLE: &str = "The demo is unavailable. Try again in a minute.";

/// Knows the key of the founder, as the guard knows the keys of the demo. Any other key finds its store broken.
struct Roles;

#[async_trait]
impl CredentialProvider for Roles {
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
        if sent != format!("Bearer {FOUNDER}") {
            return Err(Problem::unavailable("database", "Not now."));
        }
        Ok(Some(Principal {
            workspace: Workspace {
                id: WorkspaceId(Uuid::from_u128(5)),
                name: WorkspaceName::from_static("demo-founder"),
                kind: WorkspaceKind::Demo,
            },
            caller: Caller::DemoRole {
                id: "founder".to_owned(),
            },
        }))
    }
}

fn seal() -> Arc<KeySessionSeal> {
    let key = WebSessionKey::Configured(Secret::new("a-made-up-secret-of-web-sessions-for-tests"));
    Arc::new(KeySessionSeal::new(&key).expect("a seal"))
}

fn roles() -> Vec<DemoKey> {
    [("founder", FOUNDER), ("marketing-lead", BROKEN)]
        .map(|(role, key)| DemoKey {
            role: role.to_owned(),
            key: Secret::new(key),
        })
        .to_vec()
}

fn app(name: &str, sessions: Option<KeySessions>) -> Router {
    let base = door(&folder(name));
    let boot = BootSources {
        credentials: Arc::new(Roles),
        ..base.boot
    };
    let door = FrontDoor {
        boot,
        key_sessions: sessions,
        ..base
    };
    door.into_router()
}

fn sessions(seal: &Arc<KeySessionSeal>, demo: Vec<DemoKey>) -> KeySessions {
    KeySessions {
        seal: seal.clone(),
        clock: Arc::new(FixedClock::at(NOW)),
        guard: Guard::new(GuardParts {
            provider: Arc::new(NoAccounts),
            grants: Grants::default(),
            switches: Arc::new(AllOn),
            limits: RateLimits::new(HashMap::new(), Arc::new(FixedClock::at(NOW))),
            origins: OtherOrigins::default(),
            demo: true,
            body_bytes: 1024,
        }),
        demo,
    }
}

async fn open(app: &Router, origin: &str, body: String) -> Answer {
    let request = Request::post("/api/demo-session")
        .header("origin", origin)
        .header(
            "cookie",
            "pinler-id.session_token=an-account; pinler_workspace=acme",
        )
        .header("content-type", "application/json");
    let request = request.body(Body::from(body)).expect("a request");
    let answer = app.clone().oneshot(request).await.expect("an answer");
    let (parts, body) = answer.into_parts();
    let body = to_bytes(body, 65_536).await.expect("a body");
    Answer {
        status: parts.status,
        headers: parts.headers,
        text: String::from_utf8(body.to_vec()).expect("a text"),
    }
}

fn chosen(role: &str) -> String {
    json!({ "role": role }).to_string()
}

fn cookies(answer: &Answer) -> Vec<String> {
    let all = answer.headers.get_all("set-cookie").iter();
    all.map(|one| one.to_str().expect("a text").to_owned())
        .collect()
}

#[tokio::test]
async fn a_role_of_the_demo_opens_its_workspace_and_its_key_stays_sealed() {
    let seal = seal();
    let app = app("demo-session-opens", Some(sessions(&seal, roles())));
    let opened = open(&app, OWN, chosen("founder")).await;
    assert_eq!(opened.status, StatusCode::OK, "{}", opened.text);
    assert_eq!(opened.text, "{\"connected\":true}");
    assert_eq!(opened.header("cache-control"), "no-store");
    let cookies = cookies(&opened);
    assert!(
        cookies.iter().all(|cookie| !cookie.contains(FOUNDER)),
        "{cookies:?}"
    );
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
    let session = seal.open(sealed, NOW).expect("the sealed key");
    assert_eq!(session.key.reveal(), FOUNDER);
}

#[tokio::test]
async fn the_demo_refuses_in_the_order_of_the_old_web_app() {
    let seal = seal();
    let no_demo = (404, "This workspace has no demo.".to_owned());
    for (name, sessions) in [
        ("demo-session-none", None),
        ("demo-session-off", Some(sessions(&seal, Vec::new()))),
    ] {
        let refused = open(&app(name, sessions), OTHER, chosen("founder")).await;
        assert_eq!(refused.refusal(), no_demo, "{name}");
    }

    let app = app("demo-session-refused", Some(sessions(&seal, roles())));
    let elsewhere = open(&app, OTHER, "x".repeat(2048)).await;
    assert_eq!(
        elsewhere.refusal(),
        (403, "Invalid request origin.".to_owned())
    );
    let long = format!("{{\"role\":\"founder\",\"more\":\"{}\"}}", "x".repeat(1000));
    let refused = open(&app, OWN, long).await;
    assert_eq!(
        refused.refusal(),
        (413, "Demo request too large.".to_owned())
    );
    for body in [
        "not a document".to_owned(),
        json!({ "role": 5 }).to_string(),
        chosen("Founder"),
        chosen("agency-strategist"),
    ] {
        let refused = open(&app, OWN, body.clone()).await;
        let sentence = "Choose one of the demo roles.".to_owned();
        assert_eq!(refused.refusal(), (400, sentence), "{body}");
    }
    let broken = open(&app, OWN, chosen("marketing-lead")).await;
    assert_eq!(broken.refusal(), (503, UNAVAILABLE.to_owned()));
    assert!(!broken.text.contains(BROKEN));
    assert_eq!(cookies(&broken), [] as [String; 0]);
}
