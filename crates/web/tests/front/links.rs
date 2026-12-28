// SPDX-License-Identifier: Apache-2.0
//! A page opened by a shared link: its token reaches the route of its kind of link, and nothing else of the browser
//! does.

use std::collections::HashMap;
use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::http::header::{AUTHORIZATION, COOKIE};
use axum::http::request::Parts;
use ever_pinler_auth::{CredentialProvider, Grants, Guard, GuardParts, SignedIn, no_credential};
use ever_pinler_core::access::{AccessRule, CredentialNeed};
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::SystemClock;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::{LinkKind, WorkspaceName};
use ever_pinler_core::principal::{Caller, Principal, Workspace, WorkspaceKind};
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{
    AllOn, ModuleRouter, OperationPolicy, Operations, OtherOrigins, RateClass, RateLimits, cookie,
    routes,
};
use ever_pinler_plugin_api::tool::ToolPolicy;
use uuid::Uuid;

use crate::support::{ask, door, folder, request};

const REPORT: LinkKind = LinkKind::from_static("submission-report");
/// What every link that opens nothing reads, as the module of the link says it.
const UNAVAILABLE: &str = "Shared report is unavailable.";
/// The cookie of a member of another workspace, in the same browser.
const MEMBER: &str = "pinler_session=member";

fn token(letter: char) -> String {
    format!("pssr_{}", letter.to_string().repeat(43))
}

fn workspace(id: u128, name: &'static str) -> Workspace {
    Workspace {
        id: WorkspaceId(Uuid::from_u128(id)),
        name: WorkspaceName::from_static(name),
        kind: WorkspaceKind::Team,
    }
}

/// Opens the one report link it handed out, and knows a member by the cookie of a session.
struct Links;

#[async_trait]
impl CredentialProvider for Links {
    async fn resolve(
        &self,
        parts: &Parts,
        need: &CredentialNeed,
    ) -> Result<Option<Principal>, Problem> {
        if let CredentialNeed::PublicLink(kind) = need {
            let sent = parts.headers.get(AUTHORIZATION);
            let wanted = format!("Bearer {}", token('a'));
            if sent.is_none_or(|sent| sent.as_bytes() != wanted.as_bytes()) {
                return Err(Problem::not_found(UNAVAILABLE));
            }
            let caller = Caller::PublicLink {
                kind: kind.clone(),
                record: Uuid::from_u128(8),
            };
            return Ok(Some(Principal {
                workspace: workspace(1, "shared"),
                caller,
            }));
        }
        match cookie(&parts.headers, "pinler_session") {
            Some("member") => Ok(Some(Principal {
                workspace: workspace(2, "other"),
                caller: Caller::OperatorKey,
            })),
            Some(_) => Err(no_credential()),
            None => Ok(None),
        }
    }
}

#[utoipa::path(
    get,
    path = "/v1/shared/submission-reports/{projectId}",
    operation_id = "readReport"
)]
async fn read_report(caller: SignedIn, request: Request) -> String {
    let headers = request.headers();
    format!(
        "{:?} of {} cookie {}",
        caller.0.kind(),
        caller.0.workspace.name,
        headers.contains_key(COOKIE),
    )
}

#[utoipa::path(get, path = "/v1/notes", operation_id = "listNotes")]
async fn list_notes(caller: SignedIn, request: Request) -> String {
    let headers = request.headers();
    format!(
        "{:?} of {} key {}",
        caller.0.kind(),
        caller.0.workspace.name,
        headers.contains_key(AUTHORIZATION),
    )
}

/// The door before an API with a route of a report link, closed to browsers as every link route is, and a route of the
/// app.
fn app(name: &str) -> Router {
    let tool = || ToolPolicy::exempt("a test");
    let link = OperationPolicy::new(AccessRule::link(REPORT), tool()).rate(RateClass::Attempt);
    let notes = OperationPolicy::new(AccessRule::signed_in().browser_too(), tool());
    let router = ModuleRouter::<()>::new()
        .route(routes!(read_report), link)
        .route(routes!(list_notes), notes);
    let (router, document, problems) = router.into_parts();
    assert_eq!(problems, Vec::<String>::new());
    let operations = Operations::of(&document, None);
    let guard = Guard::new(GuardParts {
        provider: Arc::new(Links),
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

const REPORT_PATH: &str = "/api/v1/shared/submission-reports/p1";

#[tokio::test]
async fn a_shared_page_reads_its_report_with_the_token_alone() {
    let app = app("link-read");
    let asked = request("GET", REPORT_PATH)
        .header("authorization", format!("Bearer {}", token('a')))
        .header("cookie", MEMBER);
    let answer = ask(&app, asked).await;
    assert_eq!(answer.status.as_u16(), 200, "{}", answer.text);
    assert_eq!(answer.text, "PublicLink of shared cookie false");
    assert_eq!(answer.header("cache-control"), "no-store");
}

#[tokio::test]
async fn a_link_route_opens_nothing_for_a_session_or_another_credential() {
    let app = app("link-refused");
    let long = format!("Bearer {}a", token('a'));
    let short = format!("Bearer {}", &token('a')[..47]);
    let ended = format!("Bearer {}", token('z'));
    let refused = [
        ("the cookie of a member", None),
        ("a key of the workspace", Some("Bearer operator")),
        ("a token too long", Some(long.as_str())),
        ("a token too short", Some(short.as_str())),
        ("a token without its scheme", Some(&token('a')[..])),
        ("a token that was ended", Some(ended.as_str())),
    ];
    for (what, sent) in refused {
        let mut asked = request("GET", REPORT_PATH).header("cookie", MEMBER);
        if let Some(sent) = sent {
            asked = asked.header("authorization", sent);
        }
        let answer = ask(&app, asked).await;
        assert_eq!(answer.refusal(), (404, UNAVAILABLE.to_owned()), "{what}");
    }
}

#[tokio::test]
async fn the_token_of_a_link_signs_nobody_in_elsewhere() {
    let app = app("link-elsewhere");
    let sent = format!("Bearer {}", token('a'));
    let with_session = request("GET", "/api/v1/notes")
        .header("authorization", sent.as_str())
        .header("cookie", MEMBER);
    let answer = ask(&app, with_session).await;
    assert_eq!(answer.status.as_u16(), 200, "{}", answer.text);
    assert_eq!(answer.text, "OperatorKey of other key false");
    let alone = request("GET", "/api/v1/notes").header("authorization", sent.as_str());
    assert_eq!(ask(&app, alone).await.status.as_u16(), 401);
}
