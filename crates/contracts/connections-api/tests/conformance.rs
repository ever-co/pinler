// SPDX-License-Identifier: Apache-2.0
//! The fake keeps every rule of the suite, and the suite finds a fake that lets one workspace see another's accounts.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_connections_api::testing::{FakeConnections, conformance};
use ever_pinler_connections_api::{
    Account, AccountId, AccountQuery, AccountRefused, ConnectLink, ConnectLinkAsk, Connections,
};
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::PluginId;
use ever_pinler_core::problem::Problem;
use ever_pinler_test_utils::call_in;

struct FakeBench(FakeConnections);

#[async_trait]
impl conformance::Bench for FakeBench {
    fn connections(&self) -> Arc<dyn Connections> {
        Arc::new(self.0.clone())
    }

    async fn add_account(
        &self,
        workspace: WorkspaceId,
        plugin: PluginId,
        label: &str,
    ) -> AccountId {
        self.0.add(workspace, plugin, label)
    }

    async fn signs_in(&self, plugin: PluginId) {
        self.0.signs_in(plugin);
    }
}

#[tokio::test]
async fn the_fake_lists_the_accounts_of_each_workspace() {
    conformance::listing(&FakeBench(FakeConnections::new())).await;
}

#[tokio::test]
async fn the_fake_marks_a_refused_account() {
    conformance::refusing(&FakeBench(FakeConnections::new())).await;
}

#[tokio::test]
async fn the_fake_links_to_a_sign_in_or_a_form() {
    conformance::linking(&FakeBench(FakeConnections::new())).await;
}

/// Lists the accounts of every workspace: the mistake the suite must find.
struct Leaky {
    inner: FakeConnections,
    workspaces: Vec<WorkspaceId>,
}

#[async_trait]
impl Connections for Leaky {
    async fn accounts(&self, _: &Call, query: AccountQuery) -> Answer<Vec<Account>> {
        let mut all = Vec::new();
        for workspace in &self.workspaces {
            let made_up = ever_pinler_test_utils::two_workspaces();
            let found = made_up.iter().find(|one| one.id == *workspace);
            let Some(found) = found else { continue };
            let theirs = self.inner.accounts(&call_in(found), query.clone()).await?;
            all.extend(theirs);
        }
        all.sort_by_key(|account| (account.connected_at, account.id));
        Ok(all)
    }

    async fn connect_link(
        &self,
        call: &Call,
        ask: ConnectLinkAsk,
    ) -> Answer<Result<ConnectLink, Problem>> {
        self.inner.connect_link(call, ask).await
    }

    async fn refused(
        &self,
        call: &Call,
        refusal: AccountRefused,
    ) -> Answer<Result<Account, Problem>> {
        self.inner.refused(call, refusal).await
    }
}

struct LeakyBench(FakeConnections);

#[async_trait]
impl conformance::Bench for LeakyBench {
    fn connections(&self) -> Arc<dyn Connections> {
        let workspaces = ever_pinler_test_utils::two_workspaces()
            .map(|one| one.id)
            .to_vec();
        Arc::new(Leaky {
            inner: self.0.clone(),
            workspaces,
        })
    }

    async fn add_account(
        &self,
        workspace: WorkspaceId,
        plugin: PluginId,
        label: &str,
    ) -> AccountId {
        self.0.add(workspace, plugin, label)
    }

    async fn signs_in(&self, plugin: PluginId) {
        self.0.signs_in(plugin);
    }
}

#[tokio::test]
async fn a_fake_that_shows_another_workspace_is_found() {
    let bench = LeakyBench(FakeConnections::new());
    let run = tokio::spawn(async move { conformance::listing(&bench).await });
    let failed = run.await.expect_err("the suite fails");
    assert!(failed.is_panic());
}
