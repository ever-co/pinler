// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite, in memory and in the JSON form.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use ever_pinler_core::contract::Contract;
use ever_pinler_core::principal::Workspace;
use ever_pinler_reports_api::testing::conformance::{self, Bench};
use ever_pinler_reports_api::testing::{FakeReports, made_up_gaps};
use ever_pinler_reports_api::{Bucket, ProjectId, Reports, TopicGaps};
use ever_pinler_test_utils::CountedIds;

/// The fake, as it is or behind its JSON form, with the projects it was given.
struct FakeBench {
    fake: FakeReports,
    over_json: bool,
    projects: AtomicU64,
}

impl FakeBench {
    fn new(over_json: bool) -> Self {
        Self {
            fake: FakeReports::new(),
            over_json,
            projects: AtomicU64::new(1),
        }
    }

    fn next_project(&self) -> ProjectId {
        ProjectId(CountedIds::nth(
            self.projects.fetch_add(1, Ordering::Relaxed),
        ))
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn reports(&self) -> Arc<dyn Reports> {
        let served: Arc<dyn Reports> = Arc::new(self.fake.clone());
        if !self.over_json {
            return served;
        }
        <dyn Reports as Contract>::remote(<dyn Reports as Contract>::endpoint(served))
    }

    async fn project_with_gaps(&self, workspace: &Workspace) -> ProjectId {
        let project = self.next_project();
        self.fake.add(workspace.id, project, made_up_gaps(4));
        project
    }

    async fn project_without_answers(&self, workspace: &Workspace) -> ProjectId {
        let project = self.next_project();
        let nothing = TopicGaps {
            coverage: Bucket::ALL.into_iter().map(|bucket| (bucket, 0)).collect(),
            total_groups: 0,
            groups: Vec::new(),
        };
        self.fake.add(workspace.id, project, nothing);
        project
    }
}

macro_rules! both_forms {
    ($($part:ident),+ $(,)?) => {
        $(
            #[tokio::test]
            async fn $part() {
                conformance::$part(&FakeBench::new(false)).await;
                conformance::$part(&FakeBench::new(true)).await;
            }
        )+
    };
}

both_forms!(reading, empty, isolation, limits);
