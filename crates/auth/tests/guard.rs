// SPDX-License-Identifier: Apache-2.0
//! The guard before the operations of a module, from a request to its answer.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::{BTreeSet, HashMap};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes, to_bytes};
use axum::http::request::{Builder, Parts};
use axum::http::{HeaderMap, Method, Request, Response, StatusCode};
use ever_pinler_auth::{CredentialProvider, Grants, Guard, GuardParts, SignedIn, no_credential};
use ever_pinler_core::access::{APPROVE, AccessRule, CredentialNeed};
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::SystemClock;
use ever_pinler_core::id::{AssistantRunId, KeyId, PersonId, WorkspaceId};
use ever_pinler_core::name::{LinkKind, ModuleId, ScopeName, WorkspaceName};
use ever_pinler_core::principal::{
    Caller, Person, Principal, Role, WorksFor, Workspace, WorkspaceKind,
};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{
    AllOn, ApiResult, AppAddress, ClientAddress, FailureLog, FromBrowser, ModuleRouter,
    ModuleSwitches, Operation, OperationPolicy, Operations, Origins, OtherOrigins, Paging, Query,
    READ_SECONDS, RateClass, RateLimits, RequestKey, ThroughTool, routes,
};
use ever_pinler_plugin_api::tool::ToolPolicy;
use serde_json::Value;
use tokio::time::Instant;
use tower::ServiceExt as _;
use uuid::Uuid;

const NOTES: ModuleId = ModuleId::from_static("notes");

/// Knows one key of the operator and two of programs, of which one may approve.
struct Keys;

#[async_trait]
impl CredentialProvider for Keys {
    async fn resolve(
        &self,
        parts: &Parts,
        need: &CredentialNeed,
    ) -> Result<Option<Principal>, Problem> {
        let by_cookie = parts.headers.get("cookie");
        let Some(sent) = by_cookie.or_else(|| parts.headers.get("authorization")) else {
            return Ok(None);
        };
        let caller = match (sent.as_bytes(), need) {
            (b"Bearer operator" | b"session=operator", _) => Caller::OperatorKey,
            (b"Bearer program", _) => Caller::IntegrationKey {
                id: KeyId(Uuid::from_u128(7)),
                scopes: BTreeSet::from([ScopeName::from_static("read")]),
            },
            (b"Bearer approver", _) => Caller::IntegrationKey {
                id: KeyId(Uuid::from_u128(9)),
                scopes: BTreeSet::from([ScopeName::from_static("read"), APPROVE]),
            },
            (b"Bearer link", CredentialNeed::PublicLink(kind)) => Caller::PublicLink {
                kind: kind.clone(),
                record: Uuid::from_u128(8),
            },
            _ => return Err(no_credential()),
        };
        let workspace = Workspace {
            id: WorkspaceId(Uuid::from_u128(1)),
            name: WorkspaceName::from_static("acme"),
            kind: WorkspaceKind::Operator,
        };
        Ok(Some(Principal { workspace, caller }))
    }
}

struct AllOff;

#[async_trait]
impl ModuleSwitches for AllOff {
    async fn is_on(&self, _: &ModuleId, _: Option<&TenantScope>) -> ApiResult<bool> {
        Ok(false)
    }
}

#[utoipa::path(
    get,
    path = "/v1/notes",
    operation_id = "listNotes",
    params(Paging),
    responses((status = 200))
)]
async fn list_notes(caller: SignedIn, Query(page): Query<Paging>) -> String {
    assert_eq!(page.offset(), 0);
    caller.0.workspace.name.to_string()
}

#[utoipa::path(
    post,
    path = "/v1/notes",
    operation_id = "addNote",
    request_body = String,
    responses((status = 200))
)]
async fn add_note(body: Bytes) -> String {
    body.len().to_string()
}

#[utoipa::path(
    post,
    path = "/v1/{project}/notes/{note}/approval",
    operation_id = "approveNote",
    responses((status = 200))
)]
async fn approve_note() -> &'static str {
    "approved"
}

#[utoipa::path(
    post,
    path = "/v1/{project}/notes/{note}/publication",
    operation_id = "approvePublicNote",
    responses((status = 200))
)]
async fn approve_public_note() -> &'static str {
    "approved for everybody"
}

#[utoipa::path(
    get,
    path = "/v1/shared/{token}",
    operation_id = "readShared",
    responses((status = 200))
)]
async fn read_shared(caller: SignedIn) -> String {
    format!("{:?}", caller.0.kind())
}

#[utoipa::path(get, path = "/v1/hidden", operation_id = "hidden", responses((status = 200)))]
async fn hidden_note() -> &'static str {
    "for programs"
}

#[utoipa::path(post, path = "/v1/check", operation_id = "check", responses((status = 200)))]
async fn check(caller: Option<SignedIn>) -> &'static str {
    if caller.is_some() {
        "somebody"
    } else {
        "nobody"
    }
}

#[utoipa::path(post, path = "/v1/sign-in", operation_id = "signIn", responses((status = 200)))]
async fn sign_in() -> &'static str {
    "wrong"
}

#[utoipa::path(
    post,
    path = "/api/auth/leave",
    operation_id = "leave",
    request_body = String,
    responses((status = 200))
)]
async fn leave(headers: HeaderMap, sent: Bytes) -> String {
    let session = headers.get("cookie").and_then(|sent| sent.to_str().ok());
    format!("{} {}", session.unwrap_or("no cookie"), sent.len())
}

fn tool() -> ToolPolicy {
    ToolPolicy::exempt("a test")
}

fn notes() -> (Router, Operations) {
    let read = AccessRule::signed_in().integration(ScopeName::from_static("read"));
    let read = read.browser_too();
    let change = AccessRule::signed_in().not_in_demo("The demo keeps no notes.");
    let change = change.browser_too();
    let hidden = AccessRule::signed_in();
    let shared = AccessRule::link(LinkKind::from_static("note")).browser_too();
    let anyone = AccessRule::anyone().browser_too();
    let nobody = AccessRule::anyone().credential(CredentialNeed::None);
    let nobody = nobody.browser_too();
    let leaving = OperationPolicy::new(nobody.clone(), tool());
    let in_public = read.clone().approves("/projects/{project}/notes/{note}");
    let approval = in_public.clone().approving_keys_too();
    let router = ModuleRouter::new()
        .route(
            routes!(approve_public_note),
            OperationPolicy::new(in_public, tool()),
        )
        .route(
            routes!(approve_note),
            OperationPolicy::new(approval, tool()),
        )
        .route(routes!(list_notes), OperationPolicy::new(read, tool()))
        .route(
            routes!(add_note),
            OperationPolicy::new(change, tool())
                .max_body_bytes(8)
                .request_key(RequestKey::StoredAnswer { required: false }),
        )
        .route(routes!(hidden_note), OperationPolicy::new(hidden, tool()))
        .route(routes!(read_shared), OperationPolicy::new(shared, tool()))
        .route(
            routes!(check),
            OperationPolicy::new(anyone, tool()).origins(Origins::Any),
        )
        .route(
            routes!(sign_in),
            OperationPolicy::new(nobody, tool()).rate(RateClass::Attempt),
        )
        .route(routes!(leave), leaving);
    let (router, document, problems) = router.into_parts();
    assert_eq!(problems, Vec::<String>::new());
    (router, Operations::of(&document, Some(&NOTES)))
}

fn parts() -> GuardParts {
    let attempts = "2/60".parse().expect("limits");
    let classes = HashMap::from([(RateClass::Attempt, attempts)]);
    GuardParts {
        provider: Arc::new(Keys),
        grants: Grants::default(),
        switches: Arc::new(AllOn),
        limits: RateLimits::new(classes, Arc::new(SystemClock)),
        origins: OtherOrigins::new(vec!["https://www.example.com".to_owned()]),
        demo: false,
        body_bytes: 1024,
    }
}

fn behind(parts: GuardParts) -> Router {
    let (router, operations) = notes();
    Guard::new(parts).around(router, operations)
}

fn request(method: &str, path: &str) -> Builder {
    Request::builder().method(method).uri(path)
}

async fn ask(router: &Router, request: Request<Body>) -> Response<Body> {
    let answer = router.clone().oneshot(request).await;
    answer.expect("a router always answers")
}

async fn text(answer: Response<Body>) -> String {
    let body = to_bytes(answer.into_body(), 4096).await.expect("a body");
    String::from_utf8(body.to_vec()).expect("a text")
}

async fn problem(answer: Response<Body>) -> (StatusCode, String) {
    let status = answer.status();
    let problem: Value = serde_json::from_str(&text(answer).await).expect("a problem");
    let code = problem["code"].as_str().expect("a code");
    (status, code.to_owned())
}

#[tokio::test]
async fn a_caller_reaches_the_handler_and_the_handler_knows_who_it_is() {
    let router = behind(parts());
    let list = || request("GET", "/v1/notes");
    let answer = ask(&router, list().body(Body::empty()).expect("a request")).await;
    assert_eq!(
        problem(answer).await,
        (StatusCode::UNAUTHORIZED, "credential_required".to_owned())
    );
    for key in ["Bearer operator", "Bearer program"] {
        let asked = list().header("authorization", key);
        let answer = ask(&router, asked.body(Body::empty()).expect("a request")).await;
        let operation = answer.extensions().get::<Arc<Operation>>().cloned();
        assert_eq!(operation.expect("the operation").id, "listNotes");
        assert_eq!(text(answer).await, "acme");
    }
    let head = request("HEAD", "/v1/notes").header("authorization", "Bearer program");
    let answer = ask(&router, head.body(Body::empty()).expect("a request")).await;
    assert_eq!(answer.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_key_without_the_scope_is_refused() {
    let router = behind(parts());
    let add = request("POST", "/v1/notes").header("authorization", "Bearer program");
    let answer = ask(&router, add.body(Body::empty()).expect("a request")).await;
    let refused = (StatusCode::FORBIDDEN, "key_not_allowed".to_owned());
    assert_eq!(problem(answer).await, refused);
}

#[tokio::test]
async fn a_program_without_the_right_never_reaches_the_handler_of_a_yes() {
    let (router, operations) = notes();
    let app = AppAddress(Some(OWN.parse().expect("an address")));
    let router = Guard::for_app(parts(), app).around(router, operations);
    let approve = |what: &str, key: &'static str| {
        let path = format!("/v1/boats/notes/7/{what}");
        let asked = request("POST", &path).header("authorization", key);
        asked.body(Body::empty()).expect("a request")
    };
    for (what, key) in [
        ("approval", "Bearer program"),
        ("approval", "Bearer operator"),
        ("publication", "Bearer program"),
        ("publication", "Bearer operator"),
        ("publication", "Bearer approver"),
    ] {
        let answer = ask(&router, approve(what, key)).await;
        assert_eq!(answer.status(), StatusCode::FORBIDDEN, "{what} by {key}");
        let refusal: Value = serde_json::from_str(&text(answer).await).expect("a problem");
        let page = format!("{OWN}/projects/boats/notes/7");
        assert_eq!(refusal["code"], "needs_person");
        assert_eq!(
            refusal["message"],
            format!("A person approves this. Open {page}.")
        );
        assert_eq!(refusal["approveAt"], page);
    }
    let answer = ask(&router, approve("approval", "Bearer approver")).await;
    assert_eq!(text(answer).await, "approved");
    let unsigned = request("POST", "/v1/boats/notes/7/approval").body(Body::empty());
    let answer = ask(&router, unsigned.expect("a request")).await;
    assert_eq!(answer.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_key_of_the_operator_says_yes_at_a_page_and_never_through_a_tool() {
    let router = behind(parts());
    for (through_a_tool, expected) in [(false, StatusCode::OK), (true, StatusCode::FORBIDDEN)] {
        let asked = request("POST", "/v1/boats/notes/7/publication");
        let mut asked = passed_on(asked.header("cookie", "session=operator"), OWN);
        if through_a_tool {
            asked.extensions_mut().insert(ThroughTool);
        }
        let answer = ask(&router, asked).await;
        assert_eq!(answer.status(), expected, "tool {through_a_tool}");
    }
}

#[tokio::test]
async fn a_method_nobody_declared_is_not_there() {
    let router = behind(parts());
    let asked = request("DELETE", "/v1/notes?all=1").body(Body::empty());
    let answer = ask(&router, asked.expect("a request")).await;
    assert_eq!(answer.status(), StatusCode::NOT_FOUND);
    let body = text(answer).await;
    assert!(body.contains("Cannot DELETE /v1/notes?all=1"), "{body}");
}

#[tokio::test]
async fn a_route_past_the_declarations_stays_shut() {
    let open = Router::new().route("/v1/hidden", axum::routing::get(|| async { "open" }));
    let router = Guard::new(parts()).around(open, Operations::default());
    let asked = request("GET", "/v1/hidden").header("authorization", "Bearer operator");
    let answer = ask(&router, asked.body(Body::empty()).expect("a request")).await;
    assert_eq!(answer.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_demo_says_no_before_it_asks_who_calls() {
    let router = behind(GuardParts {
        demo: true,
        ..parts()
    });
    let add = request("POST", "/v1/notes").body(Body::empty());
    let refused = (StatusCode::FORBIDDEN, "DEMO_UNAVAILABLE".to_owned());
    assert_eq!(
        problem(ask(&router, add.expect("a request")).await).await,
        refused
    );
}

#[tokio::test]
async fn a_module_that_is_off_does_not_answer() {
    let router = behind(GuardParts {
        switches: Arc::new(AllOff),
        ..parts()
    });
    let list = request("GET", "/v1/notes").header("authorization", "Bearer operator");
    let answer = ask(&router, list.body(Body::empty()).expect("a request")).await;
    let refused = (StatusCode::FORBIDDEN, "module_off".to_owned());
    assert_eq!(problem(answer).await, refused);
}

#[tokio::test]
async fn a_body_is_as_long_as_the_operation_allows() {
    let router = behind(parts());
    let add = || request("POST", "/v1/notes").header("authorization", "Bearer operator");
    let fits = add().body(Body::from("12345678")).expect("a request");
    assert_eq!(text(ask(&router, fits).await).await, "8");

    let said = add().header("content-length", "9");
    let answer = ask(
        &router,
        said.body(Body::from("123456789")).expect("a request"),
    )
    .await;
    let refused = (StatusCode::PAYLOAD_TOO_LARGE, "body_too_large".to_owned());
    assert_eq!(problem(answer).await, refused);

    let pieces = ["12345", "6789"].map(|piece| Ok::<_, std::io::Error>(Bytes::from(piece)));
    let unsaid = Body::from_stream(futures_util::stream::iter(pieces));
    let answer = ask(&router, add().body(unsaid).expect("a request")).await;
    assert_eq!(answer.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn a_link_opens_its_operation() {
    let router = behind(parts());
    let asked = request("GET", "/v1/shared/abc").header("authorization", "Bearer link");
    let answer = ask(&router, asked.body(Body::empty()).expect("a request")).await;
    assert_eq!(text(answer).await, "PublicLink");

    let wrong = request("GET", "/v1/shared/abc").header("authorization", "Bearer wrong");
    let answer = ask(&router, wrong.body(Body::empty()).expect("a request")).await;
    assert_eq!(answer.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(answer.headers()["cache-control"], "private, no-store");
}

#[tokio::test]
async fn a_page_of_another_site_calls_what_is_open_to_it() {
    let router = behind(parts());
    let page = |method, path| request(method, path).header("origin", "https://www.example.com");
    let asked = page("OPTIONS", "/v1/check").body(Body::empty());
    let answer = ask(&router, asked.expect("a request")).await;
    assert_eq!(answer.status(), StatusCode::NO_CONTENT);
    assert_eq!(answer.headers()["access-control-max-age"], "600");

    let asked = page("POST", "/v1/check").body(Body::empty());
    let answer = ask(&router, asked.expect("a request")).await;
    let allowed = &answer.headers()["access-control-allow-origin"];
    assert_eq!(allowed, "https://www.example.com");
    assert_eq!(text(answer).await, "nobody");

    let refused = page("POST", "/v1/check").header("authorization", "Bearer wrong");
    let answer = ask(&router, refused.body(Body::empty()).expect("a request")).await;
    assert_eq!(answer.status(), StatusCode::UNAUTHORIZED);
    assert!(answer.headers().contains_key("access-control-allow-origin"));

    let asked = page("OPTIONS", "/v1/notes").body(Body::empty());
    let answer = ask(&router, asked.expect("a request")).await;
    assert_eq!(answer.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn whoever_guesses_is_counted_by_the_network() {
    let router = behind(parts());
    let from = |address: &str| {
        let address: IpAddr = address.parse().expect("an address");
        let asked = request(Method::POST.as_str(), "/v1/sign-in");
        let asked = asked.extension(ClientAddress(address));
        asked.body(Body::empty()).expect("a request")
    };
    for address in ["2001:db8::1", "2001:db8::2"] {
        assert_eq!(ask(&router, from(address)).await.status(), StatusCode::OK);
    }
    let answer = ask(&router, from("2001:db8::3")).await;
    assert!(answer.headers().contains_key("retry-after"));
    let refused = (
        StatusCode::TOO_MANY_REQUESTS,
        "too_many_requests".to_owned(),
    );
    assert_eq!(problem(answer).await, refused);
    let other = ask(&router, from("2001:db8:0:1::1")).await;
    assert_eq!(other.status(), StatusCode::OK);
}

#[test]
fn the_runs_of_a_person_share_one_count_apart_from_the_person() {
    let limits = HashMap::from([(RateClass::Standard, "2/60".parse().expect("limits"))]);
    let guard = Guard::new(GuardParts {
        limits: RateLimits::new(limits, Arc::new(SystemClock)),
        ..parts()
    });
    let mira = Person {
        id: PersonId(Uuid::from_u128(1)),
        own_workspace: WorkspaceId(Uuid::from_u128(1)),
        role: Role::Editor,
    };
    let (request, ()) = Request::new(()).into_parts();
    let may = |caller| {
        let workspace = Workspace {
            id: WorkspaceId(Uuid::from_u128(9)),
            name: WorkspaceName::from_static("acme"),
            kind: WorkspaceKind::Team,
        };
        let principal = Principal { workspace, caller };
        guard
            .take(RateClass::Standard, &principal, &request)
            .is_ok()
    };
    let run = |number, works_for| Caller::Assistant {
        assistant: None,
        run: AssistantRunId(Uuid::from_u128(number)),
        works_for,
    };
    let of_mira = |number| run(number, WorksFor::Account(mira.clone()));
    assert!(may(of_mira(1)) && may(of_mira(2)));
    assert!(!may(of_mira(3)), "a new run brings no new calls");
    assert!(may(Caller::Account(mira.clone())), "she reads her pages");
    assert!(may(run(4, WorksFor::LocalOwner)));
}

#[test]
fn a_visitor_of_the_demo_uses_up_the_calls_of_nobody_else() {
    let limits = HashMap::from([(RateClass::Standard, "1/60".parse().expect("limits"))]);
    let guard = Guard::new(GuardParts {
        limits: RateLimits::new(limits, Arc::new(SystemClock)),
        ..parts()
    });
    let founder = Principal {
        workspace: Workspace {
            id: WorkspaceId(Uuid::from_u128(9)),
            name: WorkspaceName::from_static("demo"),
            kind: WorkspaceKind::Demo,
        },
        caller: Caller::DemoRole {
            id: "founder".to_owned(),
        },
    };
    let may = |address: &str| {
        let address: IpAddr = address.parse().expect("an address");
        let request = Request::builder().extension(ClientAddress(address));
        let (request, ()) = request.body(()).expect("a request").into_parts();
        guard.take(RateClass::Standard, &founder, &request).is_ok()
    };
    assert!(may("192.0.2.1"));
    assert!(!may("192.0.2.1"));
    assert!(may("192.0.2.2"));
}

#[utoipa::path(get, path = "/v1/slow", operation_id = "readSlowly", responses((status = 200)))]
async fn read_slowly() -> &'static str {
    std::future::pending().await
}

#[utoipa::path(post, path = "/v1/slow", operation_id = "checkSlowly", responses((status = 200)))]
async fn check_slowly() -> &'static str {
    std::future::pending().await
}

#[utoipa::path(put, path = "/v1/slow", operation_id = "changeSlowly", responses((status = 200)))]
async fn change_slowly() -> &'static str {
    std::future::pending().await
}

#[tokio::test(start_paused = true)]
async fn work_ends_with_its_seconds_and_a_change_is_never_cut_in_half() {
    let anyone = || OperationPolicy::new(AccessRule::anyone(), tool());
    let slow = ModuleRouter::new()
        .route(routes!(read_slowly), anyone())
        .route(routes!(check_slowly), anyone().max_seconds(5))
        .route(routes!(change_slowly), anyone());
    let (router, document, problems) = slow.into_parts();
    assert_eq!(problems, Vec::<String>::new());
    let router = Guard::new(parts()).around(router, Operations::of(&document, Some(&NOTES)));
    let too_long = (StatusCode::GATEWAY_TIMEOUT, "took_too_long".to_owned());
    for (method, seconds) in [("GET", u64::from(READ_SECONDS)), ("POST", 5)] {
        let begun = Instant::now();
        let asked = request(method, "/v1/slow").body(Body::empty());
        let answer = ask(&router, asked.expect("a request")).await;
        assert_eq!(problem(answer).await, too_long);
        assert_eq!(begun.elapsed().as_secs(), seconds, "{method}");
    }
    let asked = request("PUT", "/v1/slow").body(Body::empty());
    let change = ask(&router, asked.expect("a request"));
    let hour = Duration::from_secs(3600);
    assert!(tokio::time::timeout(hour, change).await.is_err());
}

#[tokio::test]
async fn a_misspelled_filter_is_refused_where_an_operation_reads_a_query() {
    let router = behind(parts());
    let asked = request("GET", "/v1/notes?limit=5&offfset=10");
    let asked = asked.header("authorization", "Bearer operator");
    let answer = ask(&router, asked.body(Body::empty()).expect("a request")).await;
    assert_eq!(answer.status(), StatusCode::BAD_REQUEST);
    let body = text(answer).await;
    assert!(body.contains("property offfset should not exist"), "{body}");

    let asked = request("GET", "/v1/shared/abc?_=1").header("authorization", "Bearer link");
    let answer = ask(&router, asked.body(Body::empty()).expect("a request")).await;
    assert_eq!(answer.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_declared_request_key_is_read_and_a_handler_that_ignores_it_is_written_down() {
    let router = behind(parts());
    let add = |key: &str| {
        let add = request("POST", "/v1/notes").header("authorization", "Bearer operator");
        let add = add.header("idempotency-key", key).body(Body::from("{}"));
        add.expect("a request")
    };
    let refused = ask(&router, add("not a key")).await;
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    let answer = ask(&router, add("a-1")).await;
    let complaint = answer.extensions().get::<FailureLog>().cloned();
    assert!(complaint.expect("a line").0.contains("addNote"));
    assert_eq!(text(answer).await, "2");
}

/// What the web app passes on when a page of this site asks.
fn passed_on(asked: Builder, page: &str) -> Request<Body> {
    let asked = asked.header("origin", page).body(Body::empty());
    let (mut parts, body) = asked.expect("a request").into_parts();
    let address = AppAddress(Some(OWN.parse().expect("an address")));
    FromBrowser::mark(&mut parts, &address);
    Request::from_parts(parts, body)
}

const OWN: &str = "https://app.example.com";
const OTHER: &str = "https://www.example.com";

async fn says(router: &Router, asked: Request<Body>) -> (u16, String) {
    let answer = ask(router, asked).await;
    let status = answer.status().as_u16();
    let body = text(answer).await;
    let problem = serde_json::from_str::<Value>(&body).unwrap_or_default();
    let sentence = problem["message"].as_str().map(str::to_owned);
    (status, sentence.unwrap_or(body))
}

#[tokio::test]
async fn a_page_of_the_app_is_refused_in_one_order() {
    let router = behind(parts());
    let signed_in = |method, path| request(method, path).header("cookie", "session=operator");
    let ended = request("GET", "/v1/notes").header("cookie", "session=ended");
    let wrong = "A valid project tenant credential is required.";
    for (asked, page, status, sentence) in [
        // Not for the web app, whoever asks.
        (request("GET", "/v1/hidden"), OWN, 404, "Unknown operation."),
        (
            signed_in("GET", "/v1/hidden"),
            OWN,
            404,
            "Unknown operation.",
        ),
        (
            signed_in("PUT", "/v1/notes"),
            OWN,
            404,
            "Unknown operation.",
        ),
        (
            signed_in("POST", "/v1/hidden"),
            OTHER,
            404,
            "Unknown operation.",
        ),
        // Another site changes nothing, and hears nothing about the session.
        (
            request("POST", "/v1/notes"),
            OTHER,
            403,
            "Invalid request origin.",
        ),
        (
            signed_in("POST", "/v1/notes"),
            OTHER,
            403,
            "Invalid request origin.",
        ),
        (
            request("POST", "/v1/notes"),
            OWN,
            401,
            "Reconnect to your workspace.",
        ),
        (
            request("GET", "/v1/notes"),
            OTHER,
            401,
            "Reconnect to your workspace.",
        ),
        (ended, OWN, 401, wrong),
    ] {
        let said = says(&router, passed_on(asked, page)).await;
        assert_eq!(said, (status, sentence.to_owned()));
    }
}

#[tokio::test]
async fn the_way_of_a_request_decides_which_credential_counts() {
    let router = behind(parts());
    let by_key = || request("GET", "/v1/notes").header("authorization", "Bearer operator");
    let by_cookie = || request("GET", "/v1/notes").header("cookie", "session=operator");
    let alone = |asked: Builder| asked.body(Body::empty()).expect("a request");
    for (asked, status) in [
        (passed_on(by_cookie(), OWN), 200),
        (passed_on(by_key(), OWN), 401),
        (alone(by_key()), 200),
        (alone(by_cookie()), 401),
    ] {
        assert_eq!(says(&router, asked).await.0, status);
    }
}

/// Signing out ends the session wherever the request comes in, so its cookie stays there.
#[tokio::test]
async fn sign_in_keeps_its_cookie_and_has_its_own_sentences() {
    const LONGEST: usize = 16_384;
    let mut parts = parts();
    parts.body_bytes = 2 * LONGEST;
    let router = behind(parts);
    let leave = |length: usize, page: Option<&str>| {
        let asked = request("POST", "/api/auth/leave").header("cookie", "session=operator");
        let Some(page) = page else {
            return asked.body(Body::from("a".repeat(length)));
        };
        let (parts, _) = passed_on(asked, page).into_parts();
        Ok(Request::from_parts(parts, Body::from("a".repeat(length))))
    };
    for (length, page, status, sentence) in [
        (2, None, 200, "session=operator 2"),
        (LONGEST + 1, None, 200, "session=operator 16385"),
        (LONGEST, Some(OWN), 200, "session=operator 16384"),
        (LONGEST + 1, Some(OWN), 413, "Sign-in request too large."),
        (LONGEST + 1, Some(OTHER), 403, "Invalid sign-in origin."),
    ] {
        let asked = leave(length, page).expect("a request");
        let said = says(&router, asked).await;
        assert_eq!(said, (status, sentence.to_owned()), "{length} {page:?}");
    }
}

#[tokio::test]
async fn a_page_opened_in_another_workspace_neither_reads_nor_changes_this_one() {
    let router = behind(parts());
    let changed = "This browser works in another workspace now. Load the page again.";
    let from_page = |method, path, opened_in| {
        let asked = request(method, path).header("cookie", "session=operator");
        passed_on(asked.header("x-pinler-page-workspace", opened_in), OWN)
    };
    for (method, path, own) in [("GET", "/v1/notes", "acme"), ("POST", "/v1/notes", "0")] {
        let said = says(&router, from_page(method, path, "acme")).await;
        assert_eq!(said, (200, own.to_owned()), "{method}");
        for other in ["birch", "", "acme2", "ACME"] {
            let said = says(&router, from_page(method, path, other)).await;
            assert_eq!(said, (409, changed.to_owned()), "{method} {other}");
        }
    }
    // Whoever works in no workspace here hears that first, and a program is not asked.
    let ended = request("GET", "/v1/notes").header("cookie", "session=ended");
    let ended = passed_on(ended.header("x-pinler-page-workspace", "birch"), OWN);
    assert_eq!(says(&router, ended).await.0, 401);
    let program = request("GET", "/v1/notes").header("authorization", "Bearer operator");
    let program = program.header("x-pinler-page-workspace", "birch");
    let program = program.body(Body::empty()).expect("a request");
    assert_eq!(says(&router, program).await, (200, "acme".to_owned()));
}

#[tokio::test]
async fn an_ended_session_closes_nothing_that_is_open_to_everybody() {
    let router = behind(parts());
    for (cookie, who) in [
        ("session=ended", "nobody"),
        ("other=1", "nobody"),
        ("session=operator", "somebody"),
    ] {
        let check = request("POST", "/v1/check").header("cookie", cookie);
        let said = says(&router, passed_on(check, OWN)).await;
        assert_eq!(said, (200, who.to_owned()), "{cookie}");
    }
    let mistyped = request("POST", "/v1/check").header("authorization", "Bearer wrong");
    let mistyped = mistyped.body(Body::empty()).expect("a request");
    assert_eq!(says(&router, mistyped).await.0, 401);
}

#[tokio::test]
async fn a_page_may_send_more_than_the_operation_knows() {
    let router = behind(parts());
    let signed_in = |method, path| request(method, path).header("cookie", "session=operator");
    let list = signed_in("GET", "/v1/notes?_=17&limit=5&limit=9999");
    let said = says(&router, passed_on(list, OWN)).await;
    assert_eq!(said, (200, "acme".to_owned()));
    let add = signed_in("POST", "/v1/notes").header("idempotency-key", "no key!");
    let said = says(&router, passed_on(add, OWN)).await;
    assert_eq!(said, (200, "0".to_owned()));

    let by_key = request("GET", "/v1/notes?_=17").header("authorization", "Bearer operator");
    let by_key = by_key.body(Body::empty()).expect("a request");
    assert_eq!(says(&router, by_key).await.0, 400);
}

#[tokio::test]
async fn the_app_never_answers_another_site() {
    let router = behind(parts());
    let check = |method| passed_on(request(method, "/v1/check"), OTHER);
    let answer = ask(&router, check("OPTIONS")).await;
    assert_eq!(answer.status(), StatusCode::NOT_FOUND);
    for method in ["OPTIONS", "POST"] {
        let answer = ask(&router, check(method)).await;
        assert!(!answer.headers().contains_key("access-control-allow-origin"));
    }
}

#[tokio::test]
async fn a_connection_that_stays_open_must_come_from_a_page_of_the_app() {
    let router = behind(parts());
    let upgrade = |page| {
        let asked = request("GET", "/v1/notes").header("cookie", "session=operator");
        passed_on(asked.header("upgrade", "websocket"), page)
    };
    let refused = says(&router, upgrade(OTHER)).await;
    assert_eq!(refused, (403, "Invalid request origin.".to_owned()));
    assert_eq!(says(&router, upgrade(OWN)).await, (200, "acme".to_owned()));
}
