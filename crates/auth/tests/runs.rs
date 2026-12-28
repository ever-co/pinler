// SPDX-License-Identifier: Apache-2.0
//! A run of an assistant before the guard, with the sign-in of the server behind it: its pass opens the tools of its step
//! in its own project, as long as its person may use them, and nothing else.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use axum::{Extension, Router};
use ever_pinler_auth::native::{
    KeyBook, Keys, LinkBook, NativeParts, NativeSignIn, SessionCheck, WorkspaceChoice,
};
use ever_pinler_auth::settings::{AuthSettings, Installation, WebSessionKey};
use ever_pinler_auth::{
    CredentialProvider, Grants, Guard, GuardParts, KeySessionSeal, LocalOwner, NoAccounts, SignedIn,
};
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::id::{AssistantRunId, PersonId, WorkspaceId};
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::{Caller, Role, WorksFor, Workspace};
use ever_pinler_http::{
    AllOn, ModuleRouter, OperationPolicy, Operations, OtherOrigins, RateLimits, RunFor, RunPass,
    StepOfRun, routes,
};
use ever_pinler_identity_api::People;
use ever_pinler_identity_api::testing::{FakeIdentity, person, visitor};
use ever_pinler_plugin_api::tool::{ToolNote, ToolPolicy};
use ever_pinler_test_utils::{CountedIds, TEST_NOW, test_clock, two_workspaces};
use ever_pinler_workspaces_api::Membership;
use ever_pinler_workspaces_api::testing::FakeWorkspaces;
use serde_json::Value;
use tower::ServiceExt as _;

use uuid::Uuid;

const OPERATOR_KEY: &str = "acme-operator-key-made-up-for-tests-000";
const PROJECT: Uuid = Uuid::from_u128(0x5173);

/// How often a handler ran.
#[derive(Clone, Default)]
struct Ran(Arc<AtomicUsize>);

/// Who calls, as a handler sees it.
fn seen(ran: &Ran, SignedIn(caller): &SignedIn) -> String {
    ran.0.fetch_add(1, Ordering::SeqCst);
    let who = match &caller.caller {
        Caller::Assistant { works_for, .. } => match works_for {
            WorksFor::LocalOwner => "the local owner".to_owned(),
            WorksFor::Account(person) => format!("{:?}", person.role),
            WorksFor::Visitor(_) => "a visitor".to_owned(),
        },
        other => format!("{other:?}"),
    };
    format!("{who} in {}", caller.workspace.name)
}

#[utoipa::path(get, path = "/v1/projects/{project}/runs", operation_id = "listRuns", responses((status = 200)))]
async fn list_runs(ran: Extension<Ran>, caller: SignedIn) -> String {
    seen(&ran, &caller)
}

#[utoipa::path(post, path = "/v1/projects/{project}/price", operation_id = "priceResearch", responses((status = 200)))]
async fn price_research(ran: Extension<Ran>, caller: SignedIn) -> String {
    seen(&ran, &caller)
}

#[utoipa::path(post, path = "/v1/projects/{project}/approval", operation_id = "approvePitch", responses((status = 200)))]
async fn approve_pitch(ran: Extension<Ran>, caller: SignedIn) -> String {
    seen(&ran, &caller)
}

#[utoipa::path(get, path = "/v1/members", operation_id = "listMembers", responses((status = 200)))]
async fn list_members(ran: Extension<Ran>, caller: SignedIn) -> String {
    seen(&ran, &caller)
}

#[utoipa::path(get, path = "/v1/dashboard", operation_id = "getDashboard", responses((status = 200)))]
async fn get_dashboard(ran: Extension<Ran>, caller: SignedIn) -> String {
    seen(&ran, &caller)
}

/// Operations made up for this test. The names of the first two and the last tool are ones a run may use unattended.
fn operations() -> (Router, Operations) {
    let tool = |name| ToolPolicy::from(ToolNote::new(ToolName::from_static(name)));
    let policy = |rule: AccessRule, tool| OperationPolicy::new(rule.browser_too(), tool);
    let anybody = AccessRule::signed_in;
    let yes = anybody().approves("/projects/{project}/mentions");
    let router = ModuleRouter::new()
        .route(routes!(list_runs), policy(anybody(), tool("list_runs")))
        .route(
            routes!(price_research),
            policy(anybody(), tool("price_research")),
        )
        .route(routes!(approve_pitch), policy(yes, tool("approve_pitch")))
        .route(
            routes!(list_members),
            policy(anybody(), ToolPolicy::exempt("For people.")),
        )
        .route(
            routes!(get_dashboard),
            policy(anybody(), tool("get_dashboard")),
        );
    let (router, document, problems) = router.into_parts();
    assert_eq!(problems, Vec::<String>::new());
    (router, Operations::of(&document, None))
}

struct World {
    identity: FakeIdentity,
    members: FakeWorkspaces,
    ran: Ran,
    router: Router,
    team: Workspace,
}

fn behind(provider: Arc<dyn CredentialProvider>, ran: &Ran) -> Router {
    let (router, operations) = operations();
    let guard = Guard::new(GuardParts {
        provider,
        grants: Grants::default(),
        switches: Arc::new(AllOn),
        limits: RateLimits::new(HashMap::new(), Arc::new(test_clock())),
        origins: OtherOrigins::new(Vec::new()),
        demo: false,
        body_bytes: 1024,
    });
    guard.around(router.layer(Extension(ran.clone())), operations)
}

fn world() -> World {
    let identity = FakeIdentity::new();
    let people: Arc<dyn People> = Arc::new(identity.clone());
    let members = FakeWorkspaces::new(people.clone());
    let [team, _] = two_workspaces();
    let keys = format!(r#"{{"{}":"{OPERATOR_KEY}"}}"#, team.name);
    let source = HashMap::from([("PINLER_API_KEYS".to_owned(), keys)]);
    let settings = AuthSettings::read(&source, Installation::Hosted).expect("it starts");
    let book = KeyBook::of(&settings, std::slice::from_ref(&team)).expect("the workspace");
    let store = Arc::new(members.clone());
    let provider = NativeSignIn::new(NativeParts {
        keys: Keys::new(book, store.clone(), people),
        sessions: SessionCheck::new(&settings, Arc::new(identity.clone())),
        workspaces: WorkspaceChoice::new(store),
        links: LinkBook::default(),
        seal: Arc::new(KeySessionSeal::new(&WebSessionKey::Random).expect("a seal")),
        clock: Arc::new(test_clock()),
        ids: Arc::new(CountedIds::default()),
    });
    let ran = Ran::default();
    World {
        router: behind(Arc::new(provider), &ran),
        identity,
        members,
        ran,
        team,
    }
}

impl World {
    /// Somebody who works in the workspace of the team.
    fn colleague(&self, count: u32, role: Role) -> PersonId {
        let card = person(count);
        self.identity.add_person(card.clone());
        self.members.add_member(card.id, &self.team, role, TEST_NOW);
        card.id
    }

    fn pass(&self, works_for: RunFor) -> RunPass {
        pass_in(self.team.id, works_for)
    }
}

/// The pass of a step that names every tool of this test.
fn pass_in(workspace: WorkspaceId, works_for: RunFor) -> RunPass {
    let tools = [
        "list_runs",
        "price_research",
        "approve_pitch",
        "get_dashboard",
    ];
    RunPass::issue(StepOfRun {
        workspace,
        project: PROJECT,
        assistant: None,
        run: AssistantRunId(Uuid::from_u128(3)),
        step: 1,
        works_for,
        tools: tools.map(ToolName::from_static).into_iter().collect(),
    })
}

fn own(rest: &str) -> String {
    format!("/v1/projects/{PROJECT}/{rest}")
}

/// What a request with this pass gets: the words of the handler, or the code of the refusal.
async fn ask(router: &Router, pass: &RunPass, method: &str, path: &str) -> (u16, String) {
    let request = Request::builder().method(method).uri(path);
    // A credential beside the pass changes nothing: the run is asked, not the key.
    let request = request
        .header("authorization", format!("Bearer {OPERATOR_KEY}"))
        .extension(pass.clone())
        .body(Body::empty())
        .expect("a request");
    let answer = router.clone().oneshot(request).await.expect("an answer");
    let status = answer.status();
    let body = to_bytes(answer.into_body(), 4096).await.expect("a body");
    let text = String::from_utf8(body.to_vec()).expect("a text");
    if status == StatusCode::OK {
        return (200, text);
    }
    let problem: Value = serde_json::from_str(&text).expect("a problem");
    let code = problem["code"].as_str().expect("a code").to_owned();
    (status.as_u16(), code)
}

#[tokio::test]
async fn a_run_works_as_its_person_in_its_own_project() {
    let world = world();
    let editor = world.colleague(1, Role::Editor);
    let pass = world.pass(RunFor::Person(editor));
    for (method, path) in [("GET", "runs"), ("POST", "price")] {
        let answer = ask(&world.router, &pass, method, &own(path)).await;
        assert_eq!(answer, (200, format!("Editor in {}", world.team.name)));
    }
    let other = format!("/v1/projects/{}/runs", Uuid::from_u128(9));
    let answer = ask(&world.router, &pass, "GET", &other).await;
    assert_eq!(answer, (404, "not_found".to_owned()));
    assert_eq!(world.ran.0.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_run_of_an_owner_gets_none_of_what_only_its_owner_does() {
    let world = world();
    let owner = world.colleague(1, Role::Owner);
    let pass = world.pass(RunFor::Person(owner));
    // The step named the first and the last tool too. The first is on no list, and the last names no project.
    for (method, path) in [
        ("POST", own("approval")),
        ("GET", "/v1/members".to_owned()),
        ("GET", "/v1/dashboard".to_owned()),
    ] {
        let answer = ask(&world.router, &pass, method, &path).await;
        assert_eq!(answer, (403, "outside_its_list".to_owned()), "{path}");
    }
    assert_eq!(world.ran.0.load(Ordering::SeqCst), 0, "no handler ran");
}

#[tokio::test]
async fn a_person_who_lost_a_right_takes_it_from_their_runs_with_the_next_call() {
    let world = world();
    let colleague = world.colleague(1, Role::Editor);
    let pass = world.pass(RunFor::Person(colleague));
    let price = async || ask(&world.router, &pass, "POST", &own("price")).await;
    assert_eq!(price().await.0, 200);

    let as_viewer = || {
        let (team, viewer) = (&world.team, Role::Viewer);
        world.members.add_member(colleague, team, viewer, TEST_NOW);
    };
    as_viewer();
    assert_eq!(price().await.0, 403);
    let reads = ask(&world.router, &pass, "GET", &own("runs")).await;
    assert_eq!(reads, (200, format!("Viewer in {}", world.team.name)));

    world.members.remove_member(Membership {
        person: colleague,
        workspace: world.team.id,
    });
    let left = ask(&world.router, &pass, "GET", &own("runs")).await;
    assert_eq!(left.0, 403, "{}", left.1);

    as_viewer();
    world.identity.remove_person(colleague);
    let gone = ask(&world.router, &pass, "GET", &own("runs")).await;
    assert_eq!(gone.0, 403, "{}", gone.1);
    assert_eq!(world.ran.0.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_run_reaches_only_a_workspace_of_its_person() {
    let world = world();
    let somebody = person(1);
    world.identity.add_person(somebody.clone());
    let works_for = RunFor::Person(somebody.id);
    let runs = async |pass: RunPass| ask(&world.router, &pass, "GET", &own("runs")).await;
    let at_home = runs(pass_in(somebody.own_workspace.id, works_for)).await;
    let home = &somebody.own_workspace.name;
    assert_eq!(at_home, (200, format!("Owner in {home}")));
    assert_eq!(runs(world.pass(works_for)).await.0, 403);

    let guest = visitor(2);
    world.identity.add_person(guest.clone());
    let own_place = pass_in(guest.own_workspace.id, RunFor::Person(guest.id));
    let (status, words) = runs(own_place).await;
    assert_eq!(status, 200, "{words}");
    assert!(words.starts_with("a visitor in "), "{words}");
}

#[tokio::test]
async fn a_run_of_the_local_owner_exists_only_where_there_is_one() {
    let world = world();
    let pass = world.pass(RunFor::LocalOwner);
    let runs = async |router: &Router, pass: &RunPass| ask(router, pass, "GET", &own("runs")).await;
    assert_eq!(runs(&world.router, &pass).await.0, 401);

    let ran = Ran::default();
    let local = LocalOwner::new(world.team.clone(), Arc::new(test_clock()));
    let local = behind(Arc::new(local), &ran);
    let expected = format!("the local owner in {}", world.team.name);
    assert_eq!(runs(&local, &pass).await, (200, expected));
    let [_, other] = two_workspaces();
    let elsewhere = pass_in(other.id, RunFor::LocalOwner);
    assert_eq!(runs(&local, &elsewhere).await.0, 401);
    let of_somebody = world.pass(RunFor::Person(person(1).id));
    assert_eq!(runs(&local, &of_somebody).await.0, 401);

    let nobody = behind(Arc::new(NoAccounts), &ran);
    assert_eq!(runs(&nobody, &pass).await.0, 401);
    assert_eq!(ran.0.load(Ordering::SeqCst), 1);
}
