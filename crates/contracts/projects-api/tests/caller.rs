// SPDX-License-Identifier: Apache-2.0
//! A caller of every operation of the three contracts. It is built without any module, as the crates of the others are.

use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call, Contract, Nothing};
use ever_pinler_core::id::{KeyId, PersonId, WorkspaceId};
use ever_pinler_core::principal::Role;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_identity_api::testing::{FakeIdentity, person, person_bound_to, visitor};
use ever_pinler_identity_api::{
    EndedKeySession, People, RunPlace, SessionDigest, Sessions, SignIn, VisitorLimit, Visitors,
};
use ever_pinler_projects_api::testing::{FakeProjects, new_project};
use ever_pinler_projects_api::{Hold, HoldProject, NewProject, Project, ProjectPage, Projects};
use ever_pinler_test_utils::{CountedIds, FakeTransaction, TEST_NOW, call_in, two_workspaces};
use ever_pinler_workspaces_api::testing::FakeWorkspaces;
use ever_pinler_workspaces_api::{
    IntegrationKey, IntegrationKeys, KeyDigest, KeyScope, Membership, Memberships,
};
use time::Duration;

/// What a module holds that works with projects and asks who is calling.
struct Caller {
    sessions: Arc<dyn Sessions>,
    people: Arc<dyn People>,
    visitors: Arc<dyn Visitors>,
    sign_in: Arc<dyn SignIn>,
    memberships: Arc<dyn Memberships>,
    keys: Arc<dyn IntegrationKeys>,
    projects: Arc<dyn Projects>,
}

impl Caller {
    /// Who a session belongs to, and what they may do in a workspace.
    async fn role_behind(
        &self,
        call: &Call,
        session: SessionDigest,
        workspace: WorkspaceId,
    ) -> Answer<Option<Role>> {
        let Some(session) = self.sessions.find(call, session).await? else {
            return Ok(None);
        };
        if !session.is_open(TEST_NOW) {
            return Ok(None);
        }
        if session.person.own_workspace.id == workspace {
            return Ok(Some(Role::Owner));
        }
        let membership = Membership {
            person: session.person.id,
            workspace,
        };
        self.memberships.role(call, membership).await
    }

    /// The workspace a key works in, while it is still the one of its person.
    async fn workspace_behind(&self, call: &Call, key: KeyDigest) -> Answer<Option<WorkspaceId>> {
        let found = self.keys.find(call, key).await?;
        let Some(key) = found.filter(|key| key.is_open(TEST_NOW)) else {
            return Ok(None);
        };
        let people = self.people.find(call, vec![key.person]).await?;
        let fits = people
            .iter()
            .any(|person| person.is_proven() && person.own_workspace.id == key.workspace);
        Ok(fits.then_some(key.workspace))
    }

    /// A run needs a project of the workspace, which stays as it is, and a place.
    async fn may_start(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        project: HoldProject,
        audit_pages: u32,
    ) -> Answer<Result<Project, Problem>> {
        let project = match self.projects.hold(call, transaction, project).await? {
            Ok(project) => project,
            Err(not_found) => return Ok(Err(not_found)),
        };
        let place = RunPlace { audit_pages };
        let place = self.visitors.take_run(call, transaction, place).await?;
        Ok(place.map(|_| project))
    }
}

fn caller(identity: &FakeIdentity, workspaces: &FakeWorkspaces) -> Caller {
    let identity = Arc::new(identity.clone());
    Caller {
        sessions: identity.clone(),
        people: identity.clone(),
        visitors: identity.clone(),
        sign_in: identity.clone(),
        memberships: Arc::new(workspaces.clone()),
        keys: Arc::new(workspaces.clone()),
        projects: Arc::new(FakeProjects::new(identity)),
    }
}

#[tokio::test]
async fn a_visitor_works_and_is_stopped_at_the_same_place_everywhere() {
    let identity = FakeIdentity::new();
    let workspaces = FakeWorkspaces::new(Arc::new(identity.clone()));
    let caller = caller(&identity, &workspaces);
    let guest = visitor(1);
    let own = guest.own_workspace.clone();
    identity.add_person(guest.clone());
    let session = SessionDigest([1; 32]);
    identity.add_session(session, guest.id, TEST_NOW, TEST_NOW + Duration::WEEK);
    let call = call_in(&own);

    let role = caller.role_behind(&call, session, own.id).await;
    assert_eq!(role.expect("an answer"), Some(Role::Owner));
    let elsewhere = WorkspaceId(CountedIds::nth(7));
    let role = caller.role_behind(&call, session, elsewhere).await;
    assert_eq!(role.expect("an answer"), None);

    let made = caller.projects.create(&call, new_project(1)).await;
    let project = made.expect("an answer").expect("a project");
    let shared = HoldProject {
        id: project.id,
        hold: Hold::Shared,
    };
    let transaction = FakeTransaction::begin();
    let started = caller.may_start(&call, &transaction, shared, 10).await;
    assert_eq!(started.expect("an answer"), Ok(project.clone()));
    let started = caller.may_start(&call, &transaction, shared, 11).await;
    let refused = started.expect("an answer").expect_err("eleven pages");
    assert_eq!(refused, VisitorLimit::AuditPages.refusal());
    let place = caller
        .visitors
        .take_project(&call, &transaction, Nothing {});
    assert_eq!(place.await.expect("an answer"), Ok(Nothing {}));
    transaction.keep();

    let found = caller.projects.find(&call, project.id).await;
    assert_eq!(found.expect("an answer"), Ok(project.clone()));
    let found = caller
        .projects
        .find_in_any_workspace(&call, vec![project.id]);
    let found = found.await.expect("an answer");
    assert_eq!(found, std::slice::from_ref(&project));
    let workspace = caller.projects.workspace_of(&call, project.id).await;
    assert_eq!(workspace.expect("an answer"), Some(own.id));
    let listed = caller.projects.list(&call, ProjectPage::default()).await;
    assert_eq!(listed.expect("an answer"), [project]);
    let count = caller.projects.count(&call, Nothing {}).await;
    assert_eq!(count.expect("an answer"), 1);
    let wrong = caller.projects.create(&call, NewProject::default()).await;
    let wrong = wrong.expect("an answer").expect_err("no name, no domain");
    assert_eq!(wrong.status, 400);
}

#[tokio::test]
async fn a_key_works_while_the_workspace_is_the_one_of_its_person() {
    let identity = FakeIdentity::new();
    let workspaces = FakeWorkspaces::new(Arc::new(identity.clone()));
    let caller = caller(&identity, &workspaces);
    let ada = person(1);
    identity.add_person(ada.clone());
    let own = ada.own_workspace.clone();
    let key = IntegrationKey {
        id: KeyId(CountedIds::nth(1)),
        person: ada.id,
        workspace: own.id,
        scope: KeyScope::Read,
        ends_at: TEST_NOW + Duration::DAY,
        revoked_at: None,
        may_approve: None,
    };
    let digest = KeyDigest([1; 32]);
    workspaces.add_key(digest, key);
    let call = call_in(&own);

    let works_in = caller.workspace_behind(&call, digest).await;
    assert_eq!(works_in.expect("an answer"), Some(own.id));
    let people = caller.memberships.people_of(&call, own.id).await;
    let people: Vec<PersonId> = people
        .expect("an answer")
        .iter()
        .map(|one| one.person)
        .collect();
    assert_eq!(people, [ada.id]);
    let mine = caller.memberships.workspaces_of(&call, ada.id).await;
    assert_eq!(mine.expect("an answer").len(), 1);
    let owners = caller.people.owners_of(&call, vec![own.id]).await;
    assert_eq!(owners.expect("an answer")[0].person, ada);

    let [acme, _] = two_workspaces();
    let bound = person_bound_to(1, &acme);
    identity.add_person(bound);
    let works_in = caller.workspace_behind(&call, digest).await;
    assert_eq!(works_in.expect("an answer"), None, "they moved");

    let offer = caller.sign_in.offer(&call, Nothing {}).await;
    assert_eq!(offer.expect("an answer").demo, None);

    let pasted = SessionDigest([2; 32]);
    let ended = EndedKeySession {
        digest: pasted,
        ends_at: TEST_NOW + Duration::hours(8),
    };
    let ended = caller.sessions.end_key_session(&call, ended).await;
    ended.expect("an answer");
    let has_ended = caller.sessions.key_session_has_ended(&call, pasted).await;
    assert!(has_ended.expect("an answer"), "they signed out");
}

/// A new operation is called above as well, and then stands here.
#[test]
fn these_are_all_operations() {
    fn names<C: Contract + ?Sized>() -> Vec<String> {
        let operations = C::operations();
        let name = |operation: &str| format!("{} {operation}", C::CONTRACT);
        let names = operations.iter().map(|one| name(one.name.as_str()));
        names.collect()
    }
    let all = [
        names::<dyn Sessions>(),
        names::<dyn People>(),
        names::<dyn Visitors>(),
        names::<dyn SignIn>(),
        names::<dyn Memberships>(),
        names::<dyn IntegrationKeys>(),
        names::<dyn Projects>(),
    ];
    let expected = [
        "identity.sessions@1 find",
        "identity.sessions@1 end-key-session",
        "identity.sessions@1 key-session-has-ended",
        "identity.people@1 find",
        "identity.people@1 owners-of",
        "identity.visitors@1 take-project",
        "identity.visitors@1 take-run",
        "identity.sign-in@1 offer",
        "workspaces.memberships@1 role",
        "workspaces.memberships@1 workspaces-of",
        "workspaces.memberships@1 people-of",
        "workspaces.integration-keys@1 find",
        "workspaces.integration-keys@1 approves-for",
        "projects.registry@1 find",
        "projects.registry@1 find-in-any-workspace",
        "projects.registry@1 workspace-of",
        "projects.registry@1 hold",
        "projects.registry@1 create",
        "projects.registry@1 list",
        "projects.registry@1 time-zone",
        "projects.registry@1 count",
    ];
    assert_eq!(all.concat(), expected);
}
