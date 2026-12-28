// SPDX-License-Identifier: Apache-2.0
//! The fake of `connections.models@1` holds to the suite of the contract.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_connections_api::models::{Choices, ConnectedModel, Models};
use ever_pinler_connections_api::testing::FakeModels;
use ever_pinler_connections_api::testing::models_conformance::{self as suite, HERE, OUTSIDE};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::two_workspaces;

struct FakeBench(FakeModels);

impl FakeBench {
    fn new() -> Self {
        let fake = FakeModels::new();
        for workspace in two_workspaces() {
            for (plugin, title, on_this_computer) in
                [(OUTSIDE, "Outside", false), (HERE, "Here", true)]
            {
                let model = ConnectedModel {
                    plugin,
                    title: title.to_owned(),
                    on_this_computer,
                };
                fake.connect(workspace.id, model);
            }
        }
        Self(fake)
    }
}

#[async_trait]
impl suite::Bench for FakeBench {
    fn models(&self) -> Arc<dyn Models> {
        Arc::new(self.0.clone())
    }

    async fn save(&self, workspace: WorkspaceId, project: Option<ProjectId>, choices: Choices) {
        self.0.save(workspace, project, choices);
    }
}

#[tokio::test]
async fn nothing_chosen() {
    suite::nothing_chosen(&FakeBench::new()).await;
}

#[tokio::test]
async fn project_before_workspace() {
    suite::project_before_workspace(&FakeBench::new()).await;
}

#[tokio::test]
async fn only_the_list() {
    suite::only_the_list(&FakeBench::new()).await;
}
