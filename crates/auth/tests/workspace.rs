// SPDX-License-Identifier: Apache-2.0
//! The chosen workspace and the role in it: the own one without a read, another one only when joined.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::http::{HeaderMap, HeaderValue};
use ever_pinler_auth::native::{WORKSPACE_HEADER, WorkspaceAsk, WorkspaceChoice, WorkspaceRefusal};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Caller, Person, Principal, Role, Workspace};
use ever_pinler_identity_api::testing::{FakeIdentity, person, visitor};
use ever_pinler_identity_api::{People, PersonCard, PersonKind, Session};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use ever_pinler_workspaces_api::testing::FakeWorkspaces;
use ever_pinler_workspaces_api::{Member, Membership, Memberships, PersonWorkspace};
use time::Duration;

/// The members of the fake, counting the reads.
struct Counted {
    members: FakeWorkspaces,
    reads: AtomicUsize,
}

impl Counted {
    fn read(&self) {
        self.reads.fetch_add(1, Ordering::SeqCst);
    }
}

#[async_trait]
impl Memberships for Counted {
    async fn role(&self, call: &Call, asked: Membership) -> Answer<Option<Role>> {
        self.read();
        self.members.role(call, asked).await
    }

    async fn workspaces_of(&self, call: &Call, person: PersonId) -> Answer<Vec<PersonWorkspace>> {
        self.read();
        self.members.workspaces_of(call, person).await
    }

    async fn people_of(&self, call: &Call, workspace: WorkspaceId) -> Answer<Vec<Member>> {
        self.read();
        self.members.people_of(call, workspace).await
    }
}

struct World {
    identity: FakeIdentity,
    members: Arc<Counted>,
    choice: WorkspaceChoice,
    team: Workspace,
}

impl World {
    fn reads(&self) -> usize {
        self.members.reads.load(Ordering::SeqCst)
    }
}

fn world() -> World {
    let identity = FakeIdentity::new();
    let people: Arc<dyn People> = Arc::new(identity.clone());
    let members = Arc::new(Counted {
        members: FakeWorkspaces::new(people),
        reads: AtomicUsize::new(0),
    });
    let choice = WorkspaceChoice::new(members.clone());
    let [team, _] = two_workspaces();
    World {
        identity,
        members,
        choice,
        team,
    }
}

fn session_of(world: &World, card: &PersonCard) -> Session {
    world.identity.add_person(card.clone());
    Session {
        person: card.clone(),
        started_at: TEST_NOW - Duration::HOUR,
        ends_at: TEST_NOW + Duration::HOUR,
    }
}

async fn place(
    world: &World,
    session: &Session,
    ask: &WorkspaceAsk,
) -> Result<Principal, WorkspaceRefusal> {
    let call = call_in(&world.team);
    let placed = world.choice.principal(&call, session, ask).await;
    placed.expect("the store answers")
}

fn account(card: &PersonCard, role: Role) -> Caller {
    Caller::Account(Person {
        id: card.id,
        own_workspace: card.own_workspace.id,
        role,
    })
}

#[tokio::test]
async fn the_own_workspace_needs_no_read_and_makes_its_person_the_owner() {
    let world = world();
    let owner = person(1);
    let session = session_of(&world, &owner);
    let expected = Principal {
        workspace: owner.own_workspace.clone(),
        caller: account(&owner, Role::Owner),
    };
    let own_by_name = WorkspaceAsk::Named(owner.own_workspace.name.clone());
    for ask in [WorkspaceAsk::Own, own_by_name] {
        assert_eq!(
            place(&world, &session, &ask).await,
            Ok(expected.clone()),
            "{ask:?}"
        );
    }
    assert_eq!(world.reads(), 0);
}

#[tokio::test]
async fn a_joined_workspace_comes_with_the_role_there() {
    let world = world();
    let viewer = person(2);
    let session = session_of(&world, &viewer);
    world
        .members
        .members
        .add_member(viewer.id, &world.team, Role::Viewer, TEST_NOW);
    let ask = WorkspaceAsk::Named(world.team.name.clone());
    let placed = place(&world, &session, &ask).await.expect("joined");
    assert_eq!(placed.workspace, world.team);
    assert_eq!(placed.caller, account(&viewer, Role::Viewer));
    assert_eq!(world.reads(), 1);
}

#[tokio::test]
async fn a_workspace_not_joined_or_no_longer_listed_is_refused() {
    let world = world();
    let outsider = person(3);
    let session = session_of(&world, &outsider);
    let ask = WorkspaceAsk::Named(world.team.name.clone());
    assert_eq!(
        place(&world, &session, &ask).await,
        Err(WorkspaceRefusal::NotJoined)
    );

    world
        .members
        .members
        .add_member(outsider.id, &world.team, Role::Editor, TEST_NOW);
    assert!(place(&world, &session, &ask).await.is_ok());
    let membership = Membership {
        person: outsider.id,
        workspace: world.team.id,
    };
    world.members.members.remove_member(membership);
    assert_eq!(
        place(&world, &session, &ask).await,
        Err(WorkspaceRefusal::NotJoined)
    );
}

#[tokio::test]
async fn a_malformed_ask_is_refused_without_a_read() {
    let world = world();
    let session = session_of(&world, &person(4));
    let refused = place(&world, &session, &WorkspaceAsk::Malformed).await;
    assert_eq!(refused, Err(WorkspaceRefusal::Malformed));
    assert_eq!(world.reads(), 0);
}

#[tokio::test]
async fn a_visitor_works_in_their_own_workspace_until_it_ends() {
    let world = world();
    let guest = visitor(1);
    let session = session_of(&world, &guest);
    let placed = place(&world, &session, &WorkspaceAsk::Own)
        .await
        .expect("their own");
    let ends_at = match guest.kind {
        PersonKind::Visitor { ends_at } => Some(ends_at),
        PersonKind::Account { .. } => None,
    };
    assert!(ends_at.is_some());
    let person = Person {
        id: guest.id,
        own_workspace: guest.own_workspace.id,
        role: Role::Owner,
    };
    let expected = Caller::Visitor {
        person,
        expires_at: ends_at,
    };
    assert_eq!(placed.caller, expected);
}

fn headers(values: &[&[u8]]) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for value in values {
        let value = HeaderValue::from_bytes(value).expect("a header value");
        headers.append(WORKSPACE_HEADER, value);
    }
    headers
}

#[test]
fn the_header_asks_for_one_workspace_or_is_malformed() {
    let acme = WorkspaceAsk::Named(WorkspaceName::from_static("acme"));
    assert_eq!(WorkspaceAsk::of_header(&headers(&[])), WorkspaceAsk::Own);
    assert_eq!(WorkspaceAsk::of_header(&headers(&[b"acme"])), acme);
    let person = b"user:0f6c2a9e-3b1d-4c55-9a77-2d1e8f4b6c10";
    assert!(matches!(
        WorkspaceAsk::of_header(&headers(&[person])),
        WorkspaceAsk::Named(_)
    ));
    let wrong: [&[&[u8]]; 6] = [
        &[b""],
        &[b"acme", b"acme"],
        &[b"Acme"],
        &[b"user:short"],
        &[b"acme,other"],
        &[b"acm\xe9"],
    ];
    for values in wrong {
        assert_eq!(
            WorkspaceAsk::of_header(&headers(values)),
            WorkspaceAsk::Malformed,
            "{values:?}"
        );
    }
}

#[test]
fn a_cookie_without_a_name_asks_for_nothing() {
    let acme = WorkspaceName::from_static("acme");
    assert_eq!(WorkspaceAsk::of_cookie(None), WorkspaceAsk::Own);
    assert_eq!(
        WorkspaceAsk::of_cookie(Some(&acme)),
        WorkspaceAsk::Named(acme.clone())
    );
}

#[test]
fn the_refusals_say_what_the_old_server_said() {
    let golden = include_str!("../../../tests/golden/auth/guard.json");
    for refusal in [WorkspaceRefusal::Malformed, WorkspaceRefusal::NotJoined] {
        let quoted = format!("\"{}\"", refusal.sentence());
        assert!(golden.contains(&quoted), "{refusal:?}");
    }
}
