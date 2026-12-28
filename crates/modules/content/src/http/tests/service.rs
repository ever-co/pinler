// SPDX-License-Identifier: Apache-2.0
//! `content.plan@1`: what another module puts into the plan, in its own transaction.

use ever_pinler_content_api::{ContentPlan, HeadlinesAsked, NewHeadline, project_not_found};
use ever_pinler_core::contract::Answer;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_test_utils::call_in;

use super::*;

fn wanted(headline: &str, brief: Option<&str>) -> NewHeadline {
    NewHeadline {
        headline: headline.to_owned(),
        brief: brief.map(str::to_owned),
        query: Some("salon deposits".to_owned()),
    }
}

impl Plan {
    fn plans(&self) -> Arc<dyn ContentPlan> {
        self.server.host.service::<dyn ContentPlan>(&ContentModule)
    }

    async fn transaction(&self, workspace: &Workspace) -> TenantTxn {
        let scope = TenantScope::for_workspace(workspace.id);
        let txn = self.server.host.context(&ContentModule).txn(&scope).await;
        txn.expect("a transaction")
    }

    fn asked(&self, headlines: Vec<NewHeadline>) -> HeadlinesAsked {
        HeadlinesAsked {
            project: self.project,
            headlines,
        }
    }
}

#[tokio::test]
async fn another_module_adds_headlines_through_the_gate_of_the_plan() {
    let plan = plan().await;
    let [acme, _] = two_workspaces();
    let avoid = json!({ "avoid": ["medical advice"] });
    plan.done(Method::PUT, "settings", Some(avoid)).await;
    let asked = plan.asked(vec![
        wanted("How deposits work", Some("Almost on the first page.")),
        wanted("Medical advice for stylists", None),
        wanted("How deposits work!", None),
        wanted(&"x".repeat(161), None),
    ]);
    let txn = plan.transaction(&acme).await;
    let plans = plan.plans();
    let done = plans.add_headlines(&call_in(&acme), &txn, asked).await;
    let done = done.expect("an answer").expect("a plan");
    txn.commit().await.expect("kept");
    let added: Vec<(u32, &str)> = done
        .added
        .iter()
        .map(|one| (one.index, one.headline.as_str()))
        .collect();
    assert_eq!(added, [(0, "How deposits work")]);
    let skipped: Vec<(u32, &str)> = done
        .skipped
        .iter()
        .map(|one| (one.index, one.code.as_str()))
        .collect();
    let expected = [
        (1, "avoided-topic"),
        (2, "duplicate-in-request"),
        (3, "headline-too-long"),
    ];
    assert_eq!(skipped, expected);
    assert_eq!(
        done.skipped[0].reason,
        "The settings avoid \"medical advice\"."
    );
    let queue = plan.done(Method::GET, "queue", None).await;
    let first = &queue["items"][0];
    assert_eq!(first["id"], json!(done.added[0].id));
    assert_eq!(first["brief"], "Almost on the first page.");
    assert_eq!(first["keyword"], "salon deposits");
    assert_eq!(first["origin"], "added");
}

#[tokio::test]
async fn headlines_go_with_the_transaction_of_their_caller() {
    let plan = plan().await;
    let [acme, birch] = two_workspaces();
    let plans = plan.plans();
    let add = async |txn: &TenantTxn, workspace: &Workspace| {
        let asked = plan.asked(vec![wanted("How deposits work", None)]);
        plans.add_headlines(&call_in(workspace), txn, asked).await
    };
    let given_up = plan.transaction(&acme).await;
    let done: Answer<_> = add(&given_up, &acme).await;
    assert_eq!(done.expect("an answer").expect("a plan").added.len(), 1);
    given_up.rollback().await.expect("undone");
    let list = plan.done(Method::GET, "headlines", None).await;
    assert_eq!(list, json!([]));

    let theirs = plan.transaction(&birch).await;
    let refused = add(&theirs, &birch).await.expect("an answer");
    assert_eq!(refused, Err(project_not_found()));
}
