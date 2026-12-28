// SPDX-License-Identifier: Apache-2.0
//! The fake passes its own suite, directly and through the JSON form of the contract.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::Contract;
use ever_pinler_core::id::PersonId;
use ever_pinler_core::principal::{Role, Workspace};
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_workspaces_api::testing::FakeWorkspaces;
use ever_pinler_workspaces_api::testing::conformance::{self, Bench};
use ever_pinler_workspaces_api::{
    IntegrationKey, IntegrationKeys, KeyDigest, KeyScope, Memberships,
};
use time::OffsetDateTime;

/// The fake, with its answers read back from JSON or not.
struct FakeBench {
    identity: FakeIdentity,
    fake: FakeWorkspaces,
    as_json: bool,
}

impl FakeBench {
    fn new() -> Self {
        let identity = FakeIdentity::new();
        let fake = FakeWorkspaces::new(Arc::new(identity.clone()));
        Self {
            identity,
            fake,
            as_json: false,
        }
    }

    fn over_json() -> Self {
        Self {
            as_json: true,
            ..Self::new()
        }
    }

    fn offered<C: Contract + ?Sized>(&self, service: Arc<C>) -> Arc<C> {
        if self.as_json {
            return C::remote(C::endpoint(service));
        }
        service
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn memberships(&self) -> Arc<dyn Memberships> {
        self.offered(Arc::new(self.fake.clone()))
    }

    fn integration_keys(&self) -> Arc<dyn IntegrationKeys> {
        self.offered(Arc::new(self.fake.clone()))
    }

    fn identity(&self) -> &FakeIdentity {
        &self.identity
    }

    /// The fake keeps no list of workspaces.
    async fn add_workspace(&self, _: &Workspace) {}

    async fn add_member(
        &self,
        person: PersonId,
        workspace: &Workspace,
        role: Role,
        at: OffsetDateTime,
    ) {
        self.fake.add_member(person, workspace, role, at);
    }

    async fn add_key(&self, digest: KeyDigest, key: &IntegrationKey) {
        self.fake.add_key(digest, *key);
    }
}

#[tokio::test]
async fn members_have_their_roles_and_workspaces() {
    conformance::memberships(&FakeBench::new()).await;
    conformance::memberships(&FakeBench::over_json()).await;
}

#[tokio::test]
async fn a_workspace_lists_its_people() {
    conformance::people_of_a_workspace(&FakeBench::new()).await;
    conformance::people_of_a_workspace(&FakeBench::over_json()).await;
}

#[tokio::test]
async fn keys_are_found_by_their_digest() {
    conformance::integration_keys(&FakeBench::new()).await;
    conformance::integration_keys(&FakeBench::over_json()).await;
}

#[tokio::test]
async fn a_key_approves_for_the_owner_who_let_it() {
    conformance::keys_that_approve(&FakeBench::new()).await;
    conformance::keys_that_approve(&FakeBench::over_json()).await;
}

#[test]
fn a_digest_is_not_written_into_a_log() {
    assert_eq!(format!("{:?}", KeyDigest([7; 32])), "KeyDigest(..)");
}

#[test]
fn a_scope_has_the_name_routes_ask_for() {
    assert_eq!(KeyScope::Read.name().as_str(), "read");
    assert_eq!(KeyScope::Research.name().as_str(), "research");
}
