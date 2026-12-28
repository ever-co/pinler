// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite, in memory and in the JSON form.

use std::sync::Arc;

use ever_pinler_audits_api::testing::FakeAuditHistory;
use ever_pinler_audits_api::testing::conformance::{self, Bench, Made};
use ever_pinler_audits_api::{AuditHistory, CompletedAudit, ProjectId};
use ever_pinler_core::contract::Contract;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, two_workspaces};
use time::Duration;

struct FakeBench {
    served: Arc<dyn AuditHistory>,
    made: Made,
}

impl Bench for FakeBench {
    fn history(&self) -> Arc<dyn AuditHistory> {
        self.served.clone()
    }

    fn made(&self) -> Made {
        self.made
    }
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    let [acme, _] = two_workspaces();
    let id = CountedIds::nth;
    let made = Made {
        project: ProjectId(id(1)),
        other_project: ProjectId(id(6)),
        earlier: id(2),
        later: id(3),
        other_scope: id(4),
        running: id(5),
    };
    let fake = FakeAuditHistory::new();
    let add = |audit: uuid::Uuid, day: i64, scope: &str| {
        let audit = CompletedAudit {
            id: audit,
            created_at: TEST_NOW + Duration::days(day),
            scope: scope.to_owned(),
        };
        fake.add(acme.id, made.project, audit);
    };
    add(made.other_scope, 2, "the blog");
    add(made.later, 1, "the shop");
    add(made.earlier, 0, "the shop");
    let served: Arc<dyn AuditHistory> = Arc::new(fake);
    let over_json = <dyn AuditHistory as Contract>::remote(
        <dyn AuditHistory as Contract>::endpoint(served.clone()),
    );
    for served in [served, over_json] {
        conformance::history(&FakeBench { served, made }).await;
    }
}
