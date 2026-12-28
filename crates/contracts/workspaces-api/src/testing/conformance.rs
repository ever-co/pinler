// SPDX-License-Identifier: Apache-2.0
//! What every implementation of this contract holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn members_have_their_roles() {
//!     conformance::memberships(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, where nobody has joined anything.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::Call;
use ever_pinler_core::id::{KeyId, PersonId, WorkspaceId};
use ever_pinler_core::principal::{Role, Workspace, WorkspaceKind};
use ever_pinler_identity_api::testing::{FakeIdentity, person, person_bound_to, visitor};
use ever_pinler_identity_api::{MAX_IDS, PersonCard};
use ever_pinler_test_utils::{CountedIds, TEST_NOW, call_in, two_workspaces};
use time::{Duration, OffsetDateTime};

use crate::{
    IntegrationKey, IntegrationKeys, KeyDigest, KeyScope, Member, Membership, Memberships,
    OwnerName, PersonWorkspace,
};

/// What a suite needs of the thing it tests: its services, and a way to fill it.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The service under test.
    fn memberships(&self) -> Arc<dyn Memberships>;

    /// The service under test.
    fn integration_keys(&self) -> Arc<dyn IntegrationKeys>;

    /// The people the service under test asks for names and owners.
    fn identity(&self) -> &FakeIdentity;

    /// Makes sure that this workspace exists.
    async fn add_workspace(&self, workspace: &Workspace);

    /// Stores that a person joined a workspace.
    async fn add_member(
        &self,
        person: PersonId,
        workspace: &Workspace,
        role: Role,
        at: OffsetDateTime,
    );

    /// Stores a key, or changes the one with this id.
    async fn add_key(&self, digest: KeyDigest, key: &IntegrationKey);
}

/// A call that is not for one workspace: who is asked about says which.
fn call() -> Call {
    let [acme, _] = two_workspaces();
    Call {
        workspace: None,
        ..call_in(&acme)
    }
}

async fn known(bench: &impl Bench, person: PersonCard) -> PersonCard {
    bench.add_workspace(&person.own_workspace).await;
    bench.identity().add_person(person.clone());
    person
}

/// Acme belongs to the operator, who bound nobody to it.
async fn operated(bench: &impl Bench) -> Workspace {
    let [acme, _] = two_workspaces();
    let acme = Workspace {
        kind: WorkspaceKind::Operator,
        ..acme
    };
    bench.add_workspace(&acme).await;
    acme
}

async fn roles(bench: &impl Bench, person: &PersonCard, workspace: WorkspaceId) -> Option<Role> {
    let asked = Membership {
        person: person.id,
        workspace,
    };
    let role = bench.memberships().role(&call(), asked).await;
    role.expect("an answer")
}

async fn workspaces(bench: &impl Bench, person: PersonId) -> Vec<PersonWorkspace> {
    let listed = bench.memberships().workspaces_of(&call(), person).await;
    listed.expect("an answer")
}

async fn people(bench: &impl Bench, workspace: WorkspaceId) -> Vec<Member> {
    let listed = bench.memberships().people_of(&call(), workspace).await;
    listed.expect("an answer")
}

fn owner(person: &PersonCard) -> OwnerName {
    OwnerName {
        name: person.name.clone(),
        email: person.email.clone(),
    }
}

/// A person has a role where they joined, and the list for choosing a workspace starts with their own.
pub async fn memberships(bench: &impl Bench) {
    let ada = known(bench, person(1)).await;
    let ben = known(bench, person(2)).await;
    let guest = known(bench, visitor(1)).await;
    let acme = operated(bench).await;
    let of_ben = ben.own_workspace.clone();
    let (first, later) = (TEST_NOW, TEST_NOW + Duration::HOUR);
    bench.add_member(ada.id, &of_ben, Role::Viewer, later).await;
    bench.add_member(ada.id, &acme, Role::Editor, first).await;
    bench.add_member(ben.id, &acme, Role::Owner, later).await;

    assert_eq!(roles(bench, &ada, of_ben.id).await, Some(Role::Viewer));
    assert_eq!(roles(bench, &ada, acme.id).await, Some(Role::Editor));
    assert_eq!(roles(bench, &ben, acme.id).await, Some(Role::Owner));
    assert_eq!(roles(bench, &ben, ada.own_workspace.id).await, None);
    let own = roles(bench, &ada, ada.own_workspace.id).await;
    assert_eq!(own, None, "nobody joins their own workspace");
    let cleo = known(bench, person(3)).await;
    bench
        .add_member(cleo.id, &cleo.own_workspace, Role::Editor, first)
        .await;
    let leftover = roles(bench, &cleo, cleo.own_workspace.id).await;
    assert_eq!(
        leftover, None,
        "a row of the time they had joined gives no role"
    );

    let entry = |workspace: &Workspace, role, owner| PersonWorkspace {
        workspace: workspace.clone(),
        role,
        owner,
    };
    let expected = [
        entry(&ada.own_workspace, Role::Owner, Some(owner(&ada))),
        entry(&acme, Role::Editor, None),
        entry(&of_ben, Role::Viewer, Some(owner(&ben))),
    ];
    assert_eq!(workspaces(bench, ada.id).await, expected);
    let expected = [entry(
        &guest.own_workspace,
        Role::Owner,
        Some(owner(&guest)),
    )];
    assert_eq!(workspaces(bench, guest.id).await, expected);
    let nobody = PersonId(CountedIds::nth(7));
    assert_eq!(workspaces(bench, nobody).await, []);
}

/// The people of a workspace are those to whom it belongs, then those who joined.
pub async fn people_of_a_workspace(bench: &impl Bench) {
    let ada = known(bench, person(1)).await;
    let ben = known(bench, person(2)).await;
    let acme = operated(bench).await;
    let bound = known(bench, person_bound_to(3, &acme)).await;
    let (first, later) = (TEST_NOW, TEST_NOW + Duration::HOUR);
    bench.add_member(ada.id, &acme, Role::Viewer, later).await;
    bench.add_member(ben.id, &acme, Role::Editor, first).await;

    let entry = |person: &PersonCard, role, joined_at: Option<OffsetDateTime>| Member {
        person: person.id,
        name: person.name.clone(),
        email: person.email.clone(),
        role,
        joined_at,
        removable: joined_at.is_some(),
    };
    let expected = [
        entry(&bound, Role::Owner, None),
        entry(&ben, Role::Editor, Some(first)),
        entry(&ada, Role::Viewer, Some(later)),
    ];
    assert_eq!(people(bench, acme.id).await, expected);
    let expected = [entry(&ada, Role::Owner, None)];
    assert_eq!(people(bench, ada.own_workspace.id).await, expected);
    let unknown = WorkspaceId(CountedIds::nth(7));
    assert_eq!(people(bench, unknown).await, []);

    let more = u32::try_from(MAX_IDS).expect("a small number");
    for count in 0..more {
        let one = known(bench, person(100 + count)).await;
        bench.add_member(one.id, &acme, Role::Viewer, later).await;
    }
    let all = people(bench, acme.id).await;
    assert_eq!(all.len(), 3 + MAX_IDS, "a large workspace is complete");
}

/// A key is found by its digest with everything that decides whether it works.
pub async fn integration_keys(bench: &impl Bench) {
    let ada = known(bench, person(1)).await;
    let keys = bench.integration_keys();
    let find = async |first: u8| {
        let found = keys.find(&call(), KeyDigest([first; 32])).await;
        found.expect("an answer")
    };
    let reading = IntegrationKey {
        id: KeyId(CountedIds::nth(1)),
        person: ada.id,
        workspace: ada.own_workspace.id,
        scope: KeyScope::Read,
        ends_at: TEST_NOW + Duration::days(90),
        revoked_at: None,
        may_approve: None,
    };
    let starting = IntegrationKey {
        id: KeyId(CountedIds::nth(2)),
        scope: KeyScope::Research,
        ends_at: TEST_NOW,
        ..reading
    };
    bench.add_key(KeyDigest([1; 32]), &reading).await;
    bench.add_key(KeyDigest([2; 32]), &starting).await;
    assert_eq!(find(1).await, Some(reading));
    assert!(reading.is_open(TEST_NOW));
    let ended = find(2).await;
    assert_eq!(ended, Some(starting), "a key that has ended is still found");
    assert!(!starting.is_open(TEST_NOW), "it does not hold at its end");
    assert_eq!(find(3).await, None);

    let revoked = IntegrationKey {
        revoked_at: Some(TEST_NOW),
        ..reading
    };
    bench.add_key(KeyDigest([1; 32]), &revoked).await;
    assert_eq!(find(1).await, Some(revoked));
    assert!(!revoked.is_open(TEST_NOW));
}

/// A key approves for the owner who let it, in its own workspace, and only until the right or the key is taken back.
pub async fn keys_that_approve(bench: &impl Bench) {
    let ada = known(bench, person(1)).await;
    let ben = known(bench, person(2)).await;
    let keys = bench.integration_keys();
    let approves_for = async |id: KeyId, workspace: &Workspace| {
        let found = keys.approves_for(&call_in(workspace), id).await;
        found.expect("an answer")
    };
    let (home, elsewhere) = (&ada.own_workspace, &ben.own_workspace);
    let preparing = IntegrationKey {
        id: KeyId(CountedIds::nth(1)),
        person: ada.id,
        workspace: home.id,
        scope: KeyScope::Read,
        ends_at: TEST_NOW + Duration::days(90),
        revoked_at: None,
        may_approve: None,
    };
    let approving = IntegrationKey {
        may_approve: Some(ada.id),
        ..preparing
    };
    let digest = KeyDigest([1; 32]);
    bench.add_key(digest, &preparing).await;
    assert_eq!(approves_for(preparing.id, home).await, None);

    bench.add_key(digest, &approving).await;
    let found = keys.find(&call(), digest).await.expect("an answer");
    assert_eq!(found, Some(approving));
    assert_eq!(approves_for(approving.id, home).await, Some(ada.id));
    let there = approves_for(approving.id, elsewhere).await;
    assert_eq!(there, None, "a key of another workspace is not there");
    let unknown = approves_for(KeyId(CountedIds::nth(9)), home).await;
    assert_eq!(unknown, None);

    let revoked = IntegrationKey {
        revoked_at: Some(TEST_NOW),
        ..approving
    };
    bench.add_key(digest, &revoked).await;
    assert_eq!(approves_for(revoked.id, home).await, None);
    bench.add_key(digest, &preparing).await;
    let taken_back = approves_for(preparing.id, home).await;
    assert_eq!(taken_back, None, "the right was taken back");
}
