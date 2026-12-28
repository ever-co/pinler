// SPDX-License-Identifier: Apache-2.0
//! The fake passes its own suite, directly and through the JSON form of the contract.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::Contract;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_identity_api::testing::FakeIdentity;
use ever_pinler_projects_api::testing::FakeProjects;
use ever_pinler_projects_api::testing::conformance::{self, Bench};
use ever_pinler_projects_api::{ProjectId, Projects};
use ever_pinler_test_utils::{FakeTransaction, FakeTransactions, Transactions};

struct FakeBench {
    identity: FakeIdentity,
    fake: FakeProjects,
    projects: Arc<dyn Projects>,
}

impl FakeBench {
    fn new() -> Self {
        let identity = FakeIdentity::new();
        let fake = FakeProjects::new(Arc::new(identity.clone()));
        Self {
            identity,
            projects: Arc::new(fake.clone()),
            fake,
        }
    }

    /// With every answer read back from JSON.
    fn over_json() -> Self {
        let plain = Self::new();
        let endpoint = <dyn Projects as Contract>::endpoint(plain.projects);
        Self {
            projects: <dyn Projects as Contract>::remote(endpoint),
            ..plain
        }
    }
}

#[async_trait]
impl Transactions for FakeBench {
    type Transaction = FakeTransaction;

    async fn begin(&self, workspace: WorkspaceId) -> FakeTransaction {
        FakeTransactions.begin(workspace).await
    }

    async fn keep(&self, transaction: FakeTransaction) {
        FakeTransactions.keep(transaction).await;
    }

    async fn undo(&self, transaction: FakeTransaction) {
        FakeTransactions.undo(transaction).await;
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn projects(&self) -> Arc<dyn Projects> {
        Arc::clone(&self.projects)
    }

    fn identity(&self) -> &FakeIdentity {
        &self.identity
    }

    /// The fake keeps no list of workspaces.
    async fn add_workspace(&self, _: &Workspace) {}

    async fn choose_time_zone(&self, _: &Workspace, id: ProjectId, name: Option<&str>) {
        self.fake.choose_time_zone(id, name);
    }
}

#[tokio::test]
async fn projects_are_found_in_their_own_workspace() {
    conformance::reading(&FakeBench::new()).await;
    conformance::reading(&FakeBench::over_json()).await;
}

#[tokio::test]
async fn projects_are_listed_from_the_newest_on() {
    conformance::listing(&FakeBench::new()).await;
    conformance::listing(&FakeBench::over_json()).await;
}

#[tokio::test]
async fn projects_are_made_with_sound_details_only() {
    conformance::creating(&FakeBench::new()).await;
    conformance::creating(&FakeBench::over_json()).await;
}

#[tokio::test]
async fn projects_are_held_by_their_own_workspace() {
    conformance::holding(&FakeBench::new()).await;
}

#[tokio::test]
async fn a_project_goes_by_utc_until_somebody_chooses() {
    conformance::time_zones(&FakeBench::new()).await;
    conformance::time_zones(&FakeBench::over_json()).await;
}
