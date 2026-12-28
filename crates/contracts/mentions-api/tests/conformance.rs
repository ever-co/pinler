// SPDX-License-Identifier: Apache-2.0
//! The fake keeps the rules every implementation keeps.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::IdGenerator as _;
use ever_pinler_core::principal::Workspace;
use ever_pinler_mentions_api::Mentions;
use ever_pinler_mentions_api::testing::FakeMentions;
use ever_pinler_mentions_api::testing::conformance::{self, Bench};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::CountedIds;

#[derive(Default)]
struct FakeBench {
    fake: FakeMentions,
    ids: CountedIds,
}

#[async_trait]
impl Bench for FakeBench {
    fn service(&self) -> Arc<dyn Mentions> {
        Arc::new(self.fake.clone())
    }

    async fn with_sender(&self, workspace: &Workspace, name: &str) -> ProjectId {
        let project = ProjectId(self.ids.next());
        self.fake.add_sender(workspace.id, project, name);
        project
    }

    async fn without_sender(&self, _: &Workspace) -> ProjectId {
        ProjectId(self.ids.next())
    }
}

#[tokio::test]
async fn the_fake_keeps_the_rules_of_the_service() {
    conformance::service(&FakeBench::default()).await;
}
