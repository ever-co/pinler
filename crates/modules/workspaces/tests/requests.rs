// SPDX-License-Identifier: Apache-2.0
//! What somebody who calls the operations about members and invitations gets. Who may call them is declared, and the
//! guard has tests of its own; the role a caller has in a workspace comes with the caller here, as the guard would give it.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, Response, StatusCode, header};
use ever_pinler_auth::Grants;
use ever_pinler_core::id::KeyId;
use ever_pinler_core::principal::{Caller, Person, Principal, Role, Workspace, WorkspaceKind};
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_db::{Db, workspaces};
use ever_pinler_identity_api::testing::{FakeIdentity, person, person_bound_to};
use ever_pinler_identity_api::{People, PersonCard};
use ever_pinler_mod_workspaces::{
    OldInvitation, OldKey, WorkspacesModule, copy_old_invitation, copy_old_key,
};
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_test_utils::{TEST_NOW, join_all, operator_of, two_workspaces};
use ever_pinler_vault::fingerprint;
use ever_pinler_workspaces_api::{IntegrationKeys, KeyDigest, KeyScope, Membership, Memberships};
use serde_json::{Value, json};
use time::Duration;
use uuid::Uuid;

struct Server {
    database: TestDatabase,
    db: Db,
    host: TestHost,
    identity: FakeIdentity,
}

fn request(method: Method, path: &str, body: Option<Value>) -> Request<Body> {
    let request = Request::builder().method(method).uri(path);
    let request = match body {
        Some(body) => {
            let request = request.header(header::CONTENT_TYPE, "application/json");
            request.body(Body::from(body.to_string()))
        }
        None => request.body(Body::empty()),
    };
    request.expect("a request")
}

async fn read(answer: Response<Body>) -> Answer {
    let status = answer.status();
    let cache = answer.headers().get(header::CACHE_CONTROL);
    let cache = cache.map(|value| value.to_str().expect("a text").to_owned());
    let bytes = to_bytes(answer.into_body(), 100_000).await.expect("a body");
    let body = serde_json::from_slice(&bytes).expect("json");
    Answer {
        status,
        cache,
        body,
    }
}

/// What came back.
struct Answer {
    status: StatusCode,
    cache: Option<String>,
    body: Value,
}

async fn server() -> Server {
    let database = TestDatabase::migrated(WorkspacesModule.migrations()).await;
    let db = database.app().await;
    let identity = FakeIdentity::new();
    let people: Arc<dyn People> = Arc::new(identity.clone());
    let host = TestHost::new(db.clone()).offer::<dyn People>(people);
    Server {
        database,
        db,
        host,
        identity,
    }
}

impl Server {
    /// A person the sign-in knows, with their own workspace.
    async fn known(&self, card: PersonCard) -> PersonCard {
        self.add_workspace(&card.own_workspace).await;
        self.identity.add_person(card.clone());
        card
    }

    async fn add_workspace(&self, workspace: &Workspace) {
        let txn = self.db.plain_txn().await.expect("a transaction");
        let added = workspaces::add(&txn, workspace, TEST_NOW).await;
        added.expect("an answer");
        txn.commit().await.expect("what was done is kept");
    }

    async fn call(
        &self,
        caller: &Principal,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Answer {
        let request = request(method, path, body);
        let answer = self.host.send(&WorkspacesModule, Some(caller), request);
        read(answer.await).await
    }

    /// The same call with the guard of the server in front, which decides who may call it.
    async fn through_guard(
        &self,
        caller: &Principal,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Answer {
        let module = &WorkspacesModule;
        let grants = Grants::new(module.scopes(), module.permissions());
        let request = request(method, path, body);
        let answer = self
            .host
            .send_guarded(module, grants, Some(caller), request);
        read(answer.await).await
    }

    async fn get(&self, caller: &Principal, path: &str) -> Answer {
        self.call(caller, Method::GET, path, None).await
    }

    async fn post(&self, caller: &Principal, path: &str, body: Value) -> Answer {
        self.call(caller, Method::POST, path, Some(body)).await
    }

    async fn invite(&self, caller: &Principal, role: &str) -> Answer {
        let path = "/v1/workspace/invitations";
        self.post(caller, path, json!({ "role": role })).await
    }

    /// The token of a new invitation.
    async fn link(&self, caller: &Principal, role: &str) -> (String, Value) {
        let issued = self.invite(caller, role).await;
        assert_eq!(issued.status, StatusCode::CREATED, "{}", issued.body);
        let token = issued.body["token"].as_str().expect("a token").to_owned();
        (token, issued.body["invitation"].clone())
    }

    async fn accept(&self, caller: &Principal, token: &str) -> Answer {
        let path = "/v1/invitations/accept";
        self.post(caller, path, json!({ "token": token })).await
    }

    async fn preview(&self, caller: &Principal, token: &str) -> Answer {
        let path = "/v1/invitations/preview";
        self.post(caller, path, json!({ "token": token })).await
    }

    async fn role_of(&self, card: &PersonCard, workspace: &Workspace) -> Option<Role> {
        let memberships = self.host.service::<dyn Memberships>(&WorkspacesModule);
        let asked = Membership {
            person: card.id,
            workspace: workspace.id,
        };
        let call = self.host.context(&WorkspacesModule).call(workspace);
        memberships.role(&call, asked).await.expect("an answer")
    }

    fn later(&self) {
        self.host.clock().advance(Duration::MINUTE);
    }
}

/// The person, working in this workspace with this role.
fn as_in(card: &PersonCard, workspace: &Workspace, role: Role) -> Principal {
    Principal {
        workspace: workspace.clone(),
        caller: Caller::Account(Person {
            id: card.id,
            own_workspace: card.own_workspace.id,
            role,
        }),
    }
}

/// The person in their own workspace.
fn at_home(card: &PersonCard) -> Principal {
    as_in(card, &card.own_workspace, Role::Owner)
}

fn member_path(card: &PersonCard) -> String {
    format!("/v1/workspace/members/{}", card.id)
}

fn rows(listed: &Value, fields: &[&str]) -> Vec<Vec<Value>> {
    let listed = listed.as_array().expect("a list");
    let row = |one: &Value| fields.iter().map(|field| one[field].clone()).collect();
    listed.iter().map(row).collect()
}

/// The people of one long story: an owner, two people who join their workspace, and somebody who never does.
struct Team {
    owner: PersonCard,
    editor: PersonCard,
    viewer: PersonCard,
    stranger: PersonCard,
}

const INVITATIONS: &str = "/v1/workspace/invitations";

fn email(card: &PersonCard) -> Value {
    json!(card.email)
}

#[tokio::test]
async fn an_owner_invites_people_by_link_sets_their_roles_and_removes_them() {
    let server = server().await;
    let team = Team {
        owner: server.known(person(1)).await,
        editor: server.known(person(2)).await,
        viewer: server.known(person(3)).await,
        stranger: server.known(person(4)).await,
    };
    an_editor_joins_by_link(&server, &team).await;
    a_link_is_used_once_revoked_or_ended(&server, &team).await;
    an_owner_elsewhere_changes_nobody_here(&server, &team).await;
    roles_change_and_people_leave(&server, &team).await;
}

async fn an_editor_joins_by_link(server: &Server, team: &Team) {
    let Team {
        owner,
        editor,
        stranger,
        ..
    } = team;
    let shared = owner.own_workspace.clone();
    let at_owner = at_home(owner);
    let listed = server.get(&at_owner, "/v1/workspace/members").await;
    let fields = ["email", "role", "removable"];
    assert_eq!(
        rows(&listed.body, &fields),
        [[email(owner), json!("owner"), json!(false)]]
    );
    let wrong_role = server.invite(&at_owner, "admin").await;
    assert_eq!(wrong_role.status, StatusCode::BAD_REQUEST);
    let more = json!({ "role": "editor", "tenant": "operator" });
    let with_more = server.post(&at_owner, INVITATIONS, more).await;
    assert_eq!(with_more.status, StatusCode::BAD_REQUEST);

    let issued = server.invite(&at_owner, "editor").await;
    assert_eq!(issued.status, StatusCode::CREATED, "{}", issued.body);
    assert_eq!(issued.cache.as_deref(), Some("no-store"));
    let token = issued.body["token"].as_str().expect("a token").to_owned();
    let is_link = token
        .bytes()
        .all(|one| one.is_ascii_alphanumeric() || b"-_".contains(&one));
    assert!(token.len() == 43 && is_link, "{token}");
    let invitation = &issued.body["invitation"];
    assert_eq!(invitation["status"], "pending");
    // Written as in the recorded case "an owner invites an editor" (G25, invitations.json): milliseconds and `Z`.
    let created = invitation["createdAt"].as_str().expect("a time");
    assert_eq!(created, "2026-03-02T09:00:00.000Z");
    assert_eq!(invitation["expiresAt"], "2026-03-09T09:00:00.000Z");
    let all = server.get(&at_owner, INVITATIONS).await;
    assert!(
        !all.body.to_string().contains(&token),
        "the list never shows a link"
    );

    let at_editor = at_home(editor);
    let preview = server.preview(&at_editor, &token).await;
    let expected = json!({
        "tenant": shared.name.as_str(),
        "role": "editor",
        "expiresAt": invitation["expiresAt"],
        "invitedBy": { "name": owner.name, "email": owner.email },
        "ownerName": owner.name,
        "ownerEmail": owner.email,
        "joiningAs": { "name": editor.name, "email": editor.email },
    });
    assert_eq!((preview.status, &preview.body), (StatusCode::OK, &expected));
    assert_eq!(preview.cache.as_deref(), Some("no-store"));
    let own = server.accept(&at_owner, &token).await;
    assert_eq!(own.status, StatusCode::CONFLICT);
    assert_eq!(own.body["message"], "This workspace is already yours.");
    server.later();
    let joined = server.accept(&at_editor, &token).await;
    let expected = json!({ "tenant": shared.name.as_str(), "role": "editor" });
    assert_eq!((joined.status, &joined.body), (StatusCode::OK, &expected));
    let answer_was_lost = server.accept(&at_editor, &token).await;
    let found = (answer_was_lost.status, &answer_was_lost.body);
    assert_eq!(found, (StatusCode::OK, &expected), "the same again");
    let used = server.accept(&at_home(stranger), &token).await;
    assert_eq!(used.status, StatusCode::NOT_FOUND);
    let spent =
        "This invitation link is no longer valid. Ask the person who sent it for a new one.";
    assert_eq!(used.body["message"], spent);
    let unknown = server.accept(&at_editor, &"x".repeat(43)).await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    let choices = server.get(&at_editor, "/v1/workspaces").await;
    assert_eq!(choices.cache.as_deref(), Some("private, no-store"));
    let expected = [
        [
            json!(editor.own_workspace.name.as_str()),
            json!("owner"),
            email(editor),
        ],
        [json!(shared.name.as_str()), json!("editor"), email(owner)],
    ];
    assert_eq!(
        rows(&choices.body, &["tenant", "role", "ownerEmail"]),
        expected
    );
    let editor_there = as_in(editor, &shared, Role::Editor);
    let by_editor = server.invite(&editor_there, "viewer").await;
    assert_eq!(by_editor.status, StatusCode::FORBIDDEN);
    assert_eq!(
        server.get(&editor_there, INVITATIONS).await.status,
        StatusCode::FORBIDDEN
    );
}

async fn a_link_is_used_once_revoked_or_ended(server: &Server, team: &Team) {
    let Team {
        owner,
        editor,
        viewer,
        stranger,
    } = team;
    let at_owner = at_home(owner);
    let at_editor = at_home(editor);
    let (for_viewer, _) = server.link(&at_owner, "viewer").await;
    server.later();
    let viewer_joins = server.accept(&at_home(viewer), &for_viewer).await;
    assert_eq!(viewer_joins.status, StatusCode::OK);
    let twice = server.accept(&at_editor, &for_viewer).await;
    assert_eq!(twice.status, StatusCode::NOT_FOUND);
    let (taken_back, revoked_later) = server.link(&at_owner, "viewer").await;
    let path = format!(
        "{INVITATIONS}/{}",
        revoked_later["id"].as_str().expect("an id")
    );
    let revoked = server.call(&at_owner, Method::DELETE, &path, None).await;
    assert_eq!(
        (revoked.status, &revoked.body["status"]),
        (StatusCode::OK, &json!("revoked"))
    );
    let again = server.call(&at_owner, Method::DELETE, &path, None).await;
    assert_eq!((again.status, &again.body), (StatusCode::OK, &revoked.body));
    let preview = server.preview(&at_home(stranger), &taken_back).await;
    assert_eq!(preview.status, StatusCode::NOT_FOUND);
    let elsewhere = server.call(&at_editor, Method::DELETE, &path, None).await;
    assert_eq!(elsewhere.status, StatusCode::NOT_FOUND);
    assert_eq!(elsewhere.body["message"], "This invitation was not found.");
    server.later();
    let (ending, _) = server.link(&at_owner, "editor").await;
    server.host.clock().advance(Duration::days(7));
    let ended = server.accept(&at_home(stranger), &ending).await;
    assert_eq!(ended.status, StatusCode::NOT_FOUND);
    let statuses = server.get(&at_owner, INVITATIONS).await;
    let statuses = rows(&statuses.body, &["status"]).concat();
    assert_eq!(statuses, ["expired", "revoked", "accepted", "accepted"]);
}

/// The owner of another workspace reaches no member of this one: their own workspace is the only one they own.
async fn an_owner_elsewhere_changes_nobody_here(server: &Server, team: &Team) {
    let shared = team.owner.own_workspace.clone();
    let at_editor = at_home(&team.editor);
    let of_viewer = member_path(&team.viewer);
    let role = Some(json!({ "role": "owner" }));
    let elsewhere = [
        server
            .call(&at_editor, Method::PATCH, &of_viewer, role.clone())
            .await,
        server
            .call(&at_editor, Method::DELETE, &of_viewer, None)
            .await,
    ];
    for answer in elsewhere {
        let refusal = (answer.status, &answer.body["message"]);
        let sentence = json!("This person is not a member of this workspace.");
        assert_eq!(
            refusal,
            (StatusCode::NOT_FOUND, &sentence),
            "from another workspace"
        );
    }
    assert_eq!(
        server.role_of(&team.viewer, &shared).await,
        Some(Role::Viewer)
    );
}

async fn roles_change_and_people_leave(server: &Server, team: &Team) {
    let Team {
        owner,
        editor,
        viewer,
        stranger,
    } = team;
    let shared = owner.own_workspace.clone();
    let at_owner = at_home(owner);
    let at_editor = at_home(editor);
    let editor_there = as_in(editor, &shared, Role::Editor);
    let fields = ["email", "role", "removable"];
    let viewer_there = as_in(viewer, &shared, Role::Viewer);
    let members = server.get(&viewer_there, "/v1/workspace/members").await;
    assert_eq!(members.cache.as_deref(), Some("private, no-store"));
    let expected = [
        [email(owner), json!("owner"), json!(false)],
        [email(editor), json!("editor"), json!(true)],
        [email(viewer), json!("viewer"), json!(true)],
    ];
    assert_eq!(rows(&members.body, &fields), expected);
    let [of_owner, of_editor, of_viewer] = [owner, editor, viewer].map(member_path);
    let removing = server
        .call(&viewer_there, Method::DELETE, &of_editor, None)
        .await;
    assert_eq!(removing.status, StatusCode::FORBIDDEN);
    let role = Some(json!({ "role": "owner" }));
    let by_editor = server
        .call(&editor_there, Method::PATCH, &of_viewer, role.clone())
        .await;
    assert_eq!(by_editor.status, StatusCode::FORBIDDEN);
    let to_viewer = Some(json!({ "role": "viewer" }));
    let himself = server
        .call(&at_owner, Method::PATCH, &of_owner, to_viewer.clone())
        .await;
    assert_eq!(himself.status, StatusCode::NOT_FOUND);
    let leaving_own = server
        .call(&at_owner, Method::DELETE, &of_owner, None)
        .await;
    assert_eq!(leaving_own.status, StatusCode::NOT_FOUND);
    let no_id = "/v1/workspace/members/not*an*id";
    let no_id = server.call(&at_owner, Method::DELETE, no_id, None).await;
    let refusal = (no_id.status, &no_id.body["message"]);
    assert_eq!(
        refusal,
        (StatusCode::BAD_REQUEST, &json!("Unknown member id."))
    );
    let promoted = server
        .call(&at_owner, Method::PATCH, &of_viewer, role)
        .await;
    assert_eq!(
        (promoted.status, &promoted.body["role"]),
        (StatusCode::OK, &json!("owner"))
    );
    assert_eq!(server.role_of(viewer, &shared).await, Some(Role::Owner));

    let co_owner = as_in(viewer, &shared, Role::Owner);
    let (by_co_owner, invitation) = server.link(&co_owner, "viewer").await;
    assert_eq!(invitation["role"], "viewer");
    let offer = server.preview(&at_home(stranger), &by_co_owner).await;
    let senders = [&offer.body["invitedBy"]["email"], &offer.body["ownerEmail"]];
    assert_eq!(senders, [&email(viewer), &email(owner)]);
    let back = server
        .call(&at_owner, Method::PATCH, &of_viewer, to_viewer)
        .await;
    assert_eq!(back.status, StatusCode::OK);
    let leaves = server
        .call(&viewer_there, Method::DELETE, &of_viewer, None)
        .await;
    assert_eq!(
        (leaves.status, &leaves.body),
        (StatusCode::OK, &json!({ "status": true }))
    );
    assert_eq!(server.role_of(viewer, &shared).await, None);
    let removed = server
        .call(&at_owner, Method::DELETE, &of_editor, None)
        .await;
    assert_eq!(
        (removed.status, &removed.body),
        (StatusCode::OK, &json!({ "status": true }))
    );
    assert_eq!(server.role_of(editor, &shared).await, None);
    let choices = server.get(&at_editor, "/v1/workspaces").await;
    let expected = [[json!(editor.own_workspace.name.as_str())]];
    assert_eq!(rows(&choices.body, &["tenant"]), expected);
}

/// Through the guard of the server, in the old order: a viewer who changes something hears first that a viewer only
/// reads; an editor, and a viewer who reads the links or removes somebody else, hear that only an owner may.
#[tokio::test]
async fn only_an_owner_manages_invitations_and_roles() {
    let server = server().await;
    let owner = server.known(person(1)).await;
    let member = server.known(person(2)).await;
    let shared = owner.own_workspace.clone();
    let (token, invitation) = server.link(&at_home(&owner), "viewer").await;
    let invitation = format!(
        "/v1/workspace/invitations/{}",
        invitation["id"].as_str().expect("an id")
    );
    let of_owner = member_path(&owner);
    let asked = [
        (Method::GET, INVITATIONS, None),
        (Method::POST, INVITATIONS, Some(json!({ "role": "viewer" }))),
        (Method::DELETE, invitation.as_str(), None),
        (
            Method::PATCH,
            of_owner.as_str(),
            Some(json!({ "role": "viewer" })),
        ),
        (Method::DELETE, of_owner.as_str(), None),
    ];
    let viewer_hears = [OWNERS, VIEWERS, VIEWERS, VIEWERS, OWNERS];
    for role_there in [Role::Editor, Role::Viewer] {
        let caller = as_in(&member, &shared, role_there);
        for (index, (method, path, body)) in asked.iter().enumerate() {
            let refused = server
                .through_guard(&caller, method.clone(), path, body.clone())
                .await;
            let mut expected = OWNERS;
            if role_there == Role::Viewer {
                expected = viewer_hears[index];
            }
            let found = (
                refused.status,
                refused.body["code"].as_str(),
                refused.body["message"].as_str(),
            );
            let (code, message) = expected;
            let expected = (StatusCode::FORBIDDEN, Some(code), Some(message));
            assert_eq!(found, expected, "{role_there:?} {method} {path}");
        }
    }
    let still_open = server.preview(&at_home(&member), &token).await;
    assert_eq!(still_open.status, StatusCode::OK, "nothing was revoked");
}

/// What the module answers somebody who is no owner.
const OWNERS: (&str, &str) = (
    "owner_required",
    "Only an owner of this workspace can manage its members.",
);

/// What the guard answers a viewer who changes something, before the module is asked.
const VIEWERS: (&str, &str) = (
    "viewer_read_only",
    "Viewers can read this workspace but not change it.",
);

/// A member who opens a second link of the same workspace hears that they are in already, and the link stays open for
/// whom it was meant.
#[tokio::test]
async fn a_member_leaves_another_link_open() {
    let server = server().await;
    let owner = server.known(person(1)).await;
    let member = server.known(person(2)).await;
    let newcomer = server.known(person(3)).await;
    let shared = owner.own_workspace.clone();
    let at_owner = at_home(&owner);
    let (first, _) = server.link(&at_owner, "editor").await;
    let joined = server.accept(&at_home(&member), &first).await;
    assert_eq!(joined.status, StatusCode::OK, "{}", joined.body);

    let (second, _) = server.link(&at_owner, "viewer").await;
    let again = server.accept(&at_home(&member), &second).await;
    let refusal = (again.status, &again.body["code"], &again.body["message"]);
    let sentence = json!("You are already a member of this workspace.");
    let expected = (StatusCode::CONFLICT, &json!("member_already"), &sentence);
    assert_eq!(refusal, expected);
    assert_eq!(server.role_of(&member, &shared).await, Some(Role::Editor));

    let open = server.accept(&at_home(&newcomer), &second).await;
    let expected = json!({ "tenant": shared.name.as_str(), "role": "viewer" });
    let found = (open.status, &open.body);
    assert_eq!(found, (StatusCode::OK, &expected), "the link stayed open");
    assert_eq!(server.role_of(&newcomer, &shared).await, Some(Role::Viewer));
}

#[tokio::test]
async fn sixty_invitations_at_once_leave_fifty_open() {
    let server = server().await;
    let owner = server.known(person(1)).await;
    let caller = at_home(&owner);
    let sent = (0..60).map(|_| server.invite(&caller, "editor"));
    let answers = join_all(sent).await;
    let made = answers
        .iter()
        .filter(|one| one.status == StatusCode::CREATED);
    assert_eq!(made.count(), 50);
    let refused: Vec<_> = answers
        .iter()
        .filter(|one| one.status == StatusCode::CONFLICT)
        .collect();
    assert_eq!(refused.len(), 10);
    let sentence =
        "This workspace already has 50 open invitations. Revoke some before sending more.";
    assert!(refused.iter().all(|one| one.body["message"] == sentence));
    let listed = server.get(&caller, "/v1/workspace/invitations").await;
    assert_eq!(rows(&listed.body, &["status"]).len(), 50);

    server.host.clock().advance(Duration::days(7));
    let after_a_week = server.invite(&caller, "editor").await;
    assert_eq!(
        after_a_week.status,
        StatusCode::CREATED,
        "ended links are not open"
    );
}

#[tokio::test]
async fn of_two_people_with_one_link_one_joins() {
    let server = server().await;
    let owner = server.known(person(1)).await;
    let first = server.known(person(2)).await;
    let second = server.known(person(3)).await;
    let (token, _) = server.link(&at_home(&owner), "editor").await;
    let [first_try, second_try] = [&first, &second].map(at_home);
    let both = join_all([
        server.accept(&first_try, &token),
        server.accept(&second_try, &token),
    ]);
    let statuses: Vec<StatusCode> = both.await.iter().map(|one| one.status).collect();
    let joined = statuses.iter().filter(|status| **status == StatusCode::OK);
    assert_eq!(joined.count(), 1, "{statuses:?}");
    assert!(statuses.contains(&StatusCode::NOT_FOUND), "{statuses:?}");
    let shared = &owner.own_workspace;
    let roles = [
        server.role_of(&first, shared).await,
        server.role_of(&second, shared).await,
    ];
    assert_eq!(roles.iter().flatten().count(), 1);
}

#[tokio::test]
async fn a_bound_owner_stands_in_the_list_and_cannot_leave() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let acme = Workspace {
        kind: WorkspaceKind::Operator,
        ..acme
    };
    server.add_workspace(&acme).await;
    let bound = server.known(person_bound_to(5, &acme)).await;
    let guest = server.known(person(6)).await;
    let at_bound = at_home(&bound);
    let (token, _) = server.link(&at_bound, "viewer").await;
    let joined = server.accept(&at_home(&guest), &token).await;
    assert_eq!(joined.status, StatusCode::OK);

    let listed = server
        .get(&operator_of(&acme), "/v1/workspace/members")
        .await;
    let expected = [
        [
            json!(bound.email),
            json!("owner"),
            json!(false),
            Value::Null,
        ],
        [
            json!(guest.email),
            json!("viewer"),
            json!(true),
            json!("2026-03-02T09:00:00.000Z"),
        ],
    ];
    let fields = ["email", "role", "removable", "joinedAt"];
    assert_eq!(rows(&listed.body, &fields), expected);
    let leaving = server
        .call(&at_bound, Method::DELETE, &member_path(&bound), None)
        .await;
    assert_eq!(leaving.status, StatusCode::NOT_FOUND);
    let to_viewer = Some(json!({ "role": "viewer" }));
    let demoted = server
        .call(&at_bound, Method::PATCH, &member_path(&bound), to_viewer)
        .await;
    assert_eq!(demoted.status, StatusCode::NOT_FOUND);
    let choices = server.get(&at_bound, "/v1/workspaces").await;
    let expected = [[json!(acme.name.as_str()), json!("owner"), Value::Null]];
    assert_eq!(
        rows(&choices.body, &["tenant", "role", "ownerEmail"]),
        expected
    );
}

#[tokio::test]
async fn a_key_of_the_operator_reads_the_members_and_nothing_else() {
    let server = server().await;
    let owner = server.known(person(1)).await;
    let key = operator_of(&owner.own_workspace);
    let refused = [
        server.get(&key, "/v1/workspaces").await,
        server.invite(&key, "editor").await,
        server.get(&key, "/v1/workspace/invitations").await,
    ];
    for refused in refused {
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.body);
        assert_eq!(
            refused.body["message"],
            "Sign in to manage the members of a workspace."
        );
    }
    let members = server.get(&key, "/v1/workspace/members").await;
    assert_eq!(members.status, StatusCode::OK);
    assert_eq!(rows(&members.body, &["email"]), [[json!(owner.email)]]);
}

/// The old cases "a research key on a read route" (G21, `tests/golden/auth/guard.json`), "a read key reads the people of
/// its workspace", "a research key reads them too" and "a key cannot change a role" (G25,
/// `tests/golden/workspaces/integration-keys.json`).
#[tokio::test]
async fn both_kinds_of_keys_read_the_members_and_change_nothing() {
    let server = server().await;
    let owner = server.known(person(1)).await;
    let peer = server.known(person(2)).await;
    let home = &owner.own_workspace;
    let (link, _) = server.link(&at_home(&owner), "editor").await;
    let joined = server.accept(&at_home(&peer), &link).await;
    assert_eq!(joined.status, StatusCode::OK);
    let of_peer = member_path(&peer);
    for scope in [KeyScope::Read, KeyScope::Research] {
        let key = Principal {
            caller: Caller::IntegrationKey {
                id: KeyId(Uuid::from_u128(7)),
                scopes: BTreeSet::from([scope.name()]),
            },
            ..operator_of(home)
        };
        let path = "/v1/workspace/members";
        let members = server.through_guard(&key, Method::GET, path, None).await;
        assert_eq!(
            members.status,
            StatusCode::OK,
            "{scope:?}: {}",
            members.body
        );
        let emails = rows(&members.body, &["email"]);
        assert_eq!(emails, [[json!(owner.email)], [json!(peer.email)]]);
        let role = Some(json!({ "role": "viewer" }));
        let changed = server
            .through_guard(&key, Method::PATCH, &of_peer, role)
            .await;
        assert_eq!(changed.status, StatusCode::FORBIDDEN, "{scope:?}");
        let sentence = "This integration key does not have access to this operation.";
        assert_eq!(changed.body["message"], sentence);
    }
    assert_eq!(server.role_of(&peer, home).await, Some(Role::Editor));
}

/// A key and a link of the old product, copied in with the hex digests the old tables held, still open what they opened.
#[tokio::test]
async fn an_old_key_and_an_old_link_still_open_after_the_copy() {
    let server = server().await;
    let owner = server.known(person(1)).await;
    let guest = server.known(person(2)).await;
    let home = &owner.own_workspace;
    let key = "pnl_OldKeyOfTheOldProduct-made-up-0000000000000";
    let link = "OldLinkOfTheOldProduct-made-up-000000000000";
    let key_id = Uuid::from_u128(41);
    let old_key = OldKey {
        id: key_id,
        workspace: home.id,
        person: owner.id,
        name: "Works".to_owned(),
        scope: KeyScope::Research,
        digest: "bec095e71a2db1fe64b28e5de4761d215a7b23cfcc12dff32cdefccf023cc1fe".to_owned(),
        created_at: TEST_NOW - Duration::days(30),
        ends_at: TEST_NOW + Duration::days(60),
        revoked_at: None,
    };
    let old_link = OldInvitation {
        id: Uuid::from_u128(42),
        workspace: home.id,
        role: Role::Editor,
        token_hash: "448902e147f5eb1f90b9c64c6fbd281fc5d89cf404637d86e1d6417694263a45".to_owned(),
        created_by: Some(owner.id),
        created_at: TEST_NOW - Duration::days(1),
        ends_at: TEST_NOW + Duration::days(6),
        accepted_by: None,
        accepted_at: None,
        revoked_at: None,
    };
    let tables = server.database.owner().await;
    let txn = tables.txn().await.expect("a transaction");
    let broken = OldKey {
        id: Uuid::from_u128(43),
        digest: "a digest of another kind".to_owned(),
        ..old_key.clone()
    };
    copy_old_key(&txn, broken)
        .await
        .expect_err("a digest nothing matches is refused");
    copy_old_key(&txn, old_key).await.expect("copied");
    copy_old_invitation(&txn, old_link).await.expect("copied");
    txn.commit().await.expect("kept");

    let keys = server
        .host
        .service::<dyn IntegrationKeys>(&WorkspacesModule);
    let call = server.host.context(&WorkspacesModule).call(home);
    let found = keys.find(&call, KeyDigest(fingerprint(key))).await;
    let found = found.expect("an answer").expect("the old key opens");
    let expected = (KeyId(key_id), home.id, owner.id);
    assert_eq!((found.id, found.workspace, found.person), expected);
    let preview = server.preview(&at_home(&guest), link).await;
    assert_eq!(preview.status, StatusCode::OK, "{}", preview.body);
    assert_eq!(preview.body["role"], "editor");
    let joined = server.accept(&at_home(&guest), link).await;
    assert_eq!(joined.status, StatusCode::OK, "{}", joined.body);
    assert_eq!(server.role_of(&guest, home).await, Some(Role::Editor));
}

/// A page of the app reaches the members through the guard of the server, with the session of its browser, as the
/// page of a workspace did. Every operation of this module is open to a page (`tests/operations.rs`), so none answers a
/// page "Unknown operation.".
#[tokio::test]
async fn a_page_of_the_app_reads_the_members() {
    let server = server().await;
    let owner = server.known(person(1)).await;
    let module = &WorkspacesModule;
    let grants = Grants::new(module.scopes(), module.permissions());
    let asked = request(Method::GET, "/v1/workspace/members", None);
    let caller = at_home(&owner);
    let answer = server
        .host
        .send_from_page(module, grants, Some(&caller), asked);
    let members = read(answer.await).await;
    assert_eq!(members.status, StatusCode::OK, "{}", members.body);
    assert_eq!(rows(&members.body, &["email"]), [[json!(owner.email)]]);
}

/// An owner with somebody they made an owner of their workspace too.
struct Owners {
    owner: PersonCard,
    second: PersonCard,
    guest: PersonCard,
}

impl Owners {
    async fn at(server: &Server) -> Self {
        let owners = Self {
            owner: server.known(person(1)).await,
            second: server.known(person(2)).await,
            guest: server.known(person(3)).await,
        };
        owners.second_joins(server).await;
        owners
    }

    async fn second_joins(&self, server: &Server) {
        let (link, _) = server.link(&at_home(&self.owner), "owner").await;
        let joined = server.accept(&at_home(&self.second), &link).await;
        assert_eq!(joined.status, StatusCode::OK, "{}", joined.body);
    }

    const fn shared(&self) -> &Workspace {
        &self.owner.own_workspace
    }

    /// The second owner, as a request says it that the guard let in while they were one.
    fn second_there(&self) -> Principal {
        as_in(&self.second, self.shared(), Role::Owner)
    }
}

const SPENT: &str =
    "This invitation link is no longer valid. Ask the person who sent it for a new one.";

/// Whoever is no owner any more has no link left that brings them, or a friend, back in.
#[tokio::test]
async fn the_links_of_an_owner_end_with_their_role() {
    let server = server().await;
    let owners = Owners::at(&server).await;
    let at_owner = at_home(&owners.owner);
    let second_there = owners.second_there();
    let path = member_path(&owners.second);
    let lower = Some(json!({ "role": "editor" }));
    let ways = [
        ("lowered", &at_owner, Method::PATCH, lower),
        ("removed", &at_owner, Method::DELETE, None),
        ("left", &second_there, Method::DELETE, None),
    ];
    for (way, caller, method, body) in ways {
        let (of_owner, _) = server.link(&at_owner, "viewer").await;
        let (back_door, made) = server.link(&second_there, "owner").await;
        assert_eq!(made["invitedBy"]["email"], email(&owners.second));
        let done = server.call(caller, method, &path, body).await;
        assert_eq!(done.status, StatusCode::OK, "{way}: {}", done.body);
        let at_guest = at_home(&owners.guest);
        for refused in [
            server.preview(&at_guest, &back_door).await,
            server.accept(&at_guest, &back_door).await,
        ] {
            let found = (refused.status, &refused.body["message"]);
            assert_eq!(found, (StatusCode::NOT_FOUND, &json!(SPENT)), "{way}");
        }
        let still = server.preview(&at_guest, &of_owner).await;
        assert_eq!(still.status, StatusCode::OK, "{way}: the others stay open");
        let listed = server.get(&at_owner, INVITATIONS).await;
        let listed = listed.body.as_array().expect("a list").clone();
        let of_second = listed.iter().find(|one| one["id"] == made["id"]);
        assert_eq!(of_second.expect("it is listed")["status"], "revoked");
        // The next round starts with two owners again.
        server.call(&at_owner, Method::DELETE, &path, None).await;
        server.later();
        owners.second_joins(&server).await;
    }
}

/// The guard let the requests of the second owner in, and at the same moment the first owner removed them. Whichever is
/// first, no link of theirs stays open.
#[tokio::test]
async fn an_owner_who_is_removed_leaves_no_link_made_at_the_same_moment() {
    let server = server().await;
    let owners = Owners::at(&server).await;
    let at_owner = at_home(&owners.owner);
    let second_there = owners.second_there();
    let path = member_path(&owners.second);
    let removal = server.call(&at_owner, Method::DELETE, &path, None);
    let invites = join_all((0..12).map(|_| server.invite(&second_there, "owner")));
    let (removed, made) = tokio::join!(removal, invites);
    assert_eq!(removed.status, StatusCode::OK, "{}", removed.body);
    for one in made {
        if one.status == StatusCode::CREATED {
            let token = one.body["token"].as_str().expect("a token");
            let refused = server.accept(&at_home(&owners.guest), token).await;
            assert_eq!(refused.status, StatusCode::NOT_FOUND);
        } else {
            assert_eq!(one.body["code"], "owner_required", "{}", one.body);
        }
    }
    let after = server.invite(&second_there, "owner").await;
    assert_eq!(after.status, StatusCode::FORBIDDEN, "{}", after.body);
    let raised = Some(json!({ "role": "owner" }));
    let itself = server.call(&second_there, Method::PATCH, &path, raised);
    assert_eq!(itself.await.status, StatusCode::FORBIDDEN);
    assert_eq!(server.role_of(&owners.second, owners.shared()).await, None);
    let guest = server.role_of(&owners.guest, owners.shared()).await;
    assert_eq!(guest, None);
}

/// Of two owners who lower each other at the same moment, one stays an owner.
#[tokio::test]
async fn two_owners_do_not_lower_each_other() {
    let server = server().await;
    let owners = Owners::at(&server).await;
    let third = owners.guest.clone();
    let (link, _) = server.link(&at_home(&owners.owner), "owner").await;
    let joined = server.accept(&at_home(&third), &link).await;
    assert_eq!(joined.status, StatusCode::OK, "{}", joined.body);
    let third_there = as_in(&third, owners.shared(), Role::Owner);
    let second_there = owners.second_there();
    let lower = Some(json!({ "role": "viewer" }));
    let [of_second, of_third] = [&owners.second, &third].map(member_path);
    let (one, other) = tokio::join!(
        server.call(&second_there, Method::PATCH, &of_third, lower.clone()),
        server.call(&third_there, Method::PATCH, &of_second, lower),
    );
    let mut statuses = [one.status, other.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::FORBIDDEN]);
}

/// The operator gave a workspace to a person and then took it back. The links that person made let nobody in.
#[tokio::test]
async fn a_link_of_an_owner_the_operator_took_away_is_spent() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let acme = Workspace {
        kind: WorkspaceKind::Operator,
        ..acme
    };
    server.add_workspace(&acme).await;
    let bound = server.known(person_bound_to(5, &acme)).await;
    let guest = server.known(person(6)).await;
    let (token, _) = server.link(&at_home(&bound), "owner").await;
    let open = server.preview(&at_home(&guest), &token).await;
    assert_eq!(open.status, StatusCode::OK, "{}", open.body);
    server.known(person(5)).await;
    let refused = [
        server.preview(&at_home(&guest), &token).await,
        server.accept(&at_home(&guest), &token).await,
    ];
    for refused in refused {
        let found = (refused.status, &refused.body["message"]);
        assert_eq!(found, (StatusCode::NOT_FOUND, &json!(SPENT)));
    }
    assert_eq!(server.role_of(&guest, &acme).await, None);
}

/// Somebody who joined with a link asks again. They are answered what holds now, and the link brings nobody back in.
#[tokio::test]
async fn a_used_link_answers_the_one_who_joined_and_lets_nobody_in_again() {
    let server = server().await;
    let owners = Owners::at(&server).await;
    let at_owner = at_home(&owners.owner);
    let at_guest = at_home(&owners.guest);
    let (link, _) = server.link(&at_owner, "viewer").await;
    let both = tokio::join!(
        server.accept(&at_guest, &link),
        server.accept(&at_guest, &link)
    );
    for joined in [both.0, both.1] {
        let found = (joined.status, &joined.body["role"]);
        assert_eq!(found, (StatusCode::OK, &json!("viewer")));
    }
    let written = server.host.audit();
    let kinds = written.iter().map(|one| one.entry_type.as_str());
    let joined = kinds.filter(|kind| *kind == "workspaces.member.joined");
    assert_eq!(
        joined.count(),
        2,
        "the second owner and the guest, once each"
    );

    let path = member_path(&owners.guest);
    let role = Some(json!({ "role": "editor" }));
    server.call(&at_owner, Method::PATCH, &path, role).await;
    let again = server.accept(&at_guest, &link).await;
    let expected = json!({ "tenant": owners.shared().name.as_str(), "role": "editor" });
    assert_eq!((again.status, &again.body), (StatusCode::OK, &expected));

    server.call(&at_owner, Method::DELETE, &path, None).await;
    let removed = server.accept(&at_guest, &link).await;
    let found = (removed.status, &removed.body["message"]);
    assert_eq!(found, (StatusCode::NOT_FOUND, &json!(SPENT)));
    let role = server.role_of(&owners.guest, owners.shared()).await;
    assert_eq!(role, None);
}

/// The operator gave a workspace to a person, who made somebody else an owner, and then took it back. Whoever is the
/// only owner now stays one until there is another.
#[tokio::test]
async fn the_last_owner_of_a_workspace_neither_leaves_nor_steps_down() {
    let server = server().await;
    let [acme, _] = two_workspaces();
    let acme = Workspace {
        kind: WorkspaceKind::Operator,
        ..acme
    };
    server.add_workspace(&acme).await;
    let bound = server.known(person_bound_to(5, &acme)).await;
    let second = server.known(person(6)).await;
    let third = server.known(person(7)).await;
    let there = as_in(&second, &acme, Role::Owner);
    let path = member_path(&second);
    let lower = || Some(json!({ "role": "editor" }));
    let join = async |maker: &Principal, guest: &PersonCard| {
        let (link, _) = server.link(maker, "owner").await;
        let joined = server.accept(&at_home(guest), &link).await;
        assert_eq!(joined.status, StatusCode::OK, "{}", joined.body);
    };
    join(&at_home(&bound), &second).await;
    // As long as the workspace is somebody's own, everybody else may go.
    let lowered = server.call(&there, Method::PATCH, &path, lower()).await;
    assert_eq!(lowered.status, StatusCode::OK, "{}", lowered.body);
    let left = server.call(&there, Method::DELETE, &path, None).await;
    assert_eq!(left.status, StatusCode::OK, "{}", left.body);
    join(&at_home(&bound), &second).await;

    server.known(person(5)).await;
    let sentence = "You are the only owner of this workspace. Make somebody else an owner first.";
    for refused in [
        server.call(&there, Method::PATCH, &path, lower()).await,
        server.call(&there, Method::DELETE, &path, None).await,
    ] {
        let found = (refused.status, &refused.body["message"]);
        assert_eq!(found, (StatusCode::CONFLICT, &json!(sentence)));
    }
    assert_eq!(server.role_of(&second, &acme).await, Some(Role::Owner));
    let same = Some(json!({ "role": "owner" }));
    let kept = server.call(&there, Method::PATCH, &path, same).await;
    assert_eq!(kept.status, StatusCode::OK, "{}", kept.body);

    join(&there, &third).await;
    let left = server.call(&there, Method::DELETE, &path, None).await;
    assert_eq!(left.status, StatusCode::OK, "{}", left.body);
    assert_eq!(server.role_of(&third, &acme).await, Some(Role::Owner));
}

/// Owners read who made a link and who used it.
#[tokio::test]
async fn the_list_of_links_says_who_made_and_who_used_each() {
    let server = server().await;
    let owners = Owners::at(&server).await;
    server.later();
    server.link(&owners.second_there(), "viewer").await;
    let listed = server.get(&at_home(&owners.owner), INVITATIONS).await;
    let named = |card: &PersonCard| json!({ "name": card.name, "email": card.email });
    let expected = [
        [json!("pending"), named(&owners.second), Value::Null],
        [
            json!("accepted"),
            named(&owners.owner),
            named(&owners.second),
        ],
    ];
    let fields = ["status", "invitedBy", "acceptedBy"];
    assert_eq!(rows(&listed.body, &fields), expected);
}

/// The record of changes says who let whom in and out. It names people and links by id, and never holds a token or an
/// address.
#[tokio::test]
async fn every_change_of_the_people_stands_in_the_record() {
    let server = server().await;
    let owners = Owners::at(&server).await;
    let at_owner = at_home(&owners.owner);
    let path = member_path(&owners.second);
    for role in ["editor", "editor"] {
        let role = Some(json!({ "role": role }));
        let lowered = server.call(&at_owner, Method::PATCH, &path, role).await;
        assert_eq!(lowered.status, StatusCode::OK, "{}", lowered.body);
    }
    let there = as_in(&owners.second, owners.shared(), Role::Editor);
    let left = server.call(&there, Method::DELETE, &path, None).await;
    assert_eq!(left.status, StatusCode::OK, "{}", left.body);
    owners.second_joins(&server).await;
    let removed = server.call(&at_owner, Method::DELETE, &path, None).await;
    assert_eq!(removed.status, StatusCode::OK, "{}", removed.body);

    let written = server.host.audit();
    let kinds: Vec<_> = written.iter().map(|one| one.entry_type.as_str()).collect();
    let expected = [
        "workspaces.member.invited",
        "workspaces.member.joined",
        "workspaces.member.role",
        "workspaces.member.left",
        "workspaces.member.invited",
        "workspaces.member.joined",
        "workspaces.member.removed",
    ];
    assert_eq!(kinds, expected, "a role that stays the same is no change");
    let role = &written[2];
    let second = owners.second.id.uuid();
    assert_eq!(role.record, Some(second));
    let details = json!({ "from": "owner", "to": "editor" });
    assert_eq!(Value::Object(role.details.clone()), details);
    let joined = &written[1].details["invitation"];
    let invited = written[0].record.expect("the invitation");
    assert_eq!(joined, &json!(invited.to_string()));
    let all = format!("{written:?}");
    for card in [&owners.owner, &owners.second] {
        let address = card.email.as_deref().expect("an address");
        assert!(!all.contains(address), "{all}");
    }
}
