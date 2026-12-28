// SPDX-License-Identifier: Apache-2.0
//! What the module refuses, and the sentence it says.

use std::collections::BTreeMap;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::TableName;
use ever_pinler_mod_audits::AuditsModule;
use ever_pinler_module_api::{ExportSink, Module, PlanError};
use ever_pinler_test_utils::two_workspaces;
use serde_json::{Value, json};

use crate::support::{OTHER_PROJECT, PROJECT, start};

#[tokio::test]
async fn a_crawl_stays_on_the_site_of_its_project_and_runs_alone() {
    let running = start().await;
    let path = format!("POST /v1/projects/{PROJECT}/crawls");
    let away = json!({ "start": "https://elsewhere.test/" });
    let (status, answer) = running.send("owner acme", &path, Some(away)).await;
    assert_eq!(status.as_u16(), 400);
    assert_eq!(
        answer["message"], "The start must be an address of shop.test.",
        "{answer}"
    );
    let slow = json!({ "pauseMs": 10 });
    let (status, answer) = running.send("owner acme", &path, Some(slow)).await;
    assert_eq!(status.as_u16(), 400);
    assert_eq!(
        answer["message"], "The pause must be at least 100 milliseconds.",
        "{answer}"
    );
    running.done("owner acme", &path, Some(json!({}))).await;
    let other = format!("POST /v1/projects/{OTHER_PROJECT}/crawls");
    let (status, answer) = running.send("owner acme", &other, Some(json!({}))).await;
    assert_eq!(status.as_u16(), 409);
    assert_eq!(
        answer["message"],
        "Another crawl of this workspace is running or paused. Stop it first."
    );
}

#[tokio::test]
async fn a_plan_with_a_password_or_too_many_patterns_is_refused() {
    let running = start().await;
    let path = format!("POST /v1/projects/{PROJECT}/crawls");
    let refusals = [
        (
            json!({ "start": "https://someone:secret@shop.test/" }),
            "The start must not hold a user name or a password.",
        ),
        (
            json!({ "exclude": vec!["/a/*"; 21] }),
            "A crawl takes at most 20 patterns to include and 20 to leave out.",
        ),
        (
            json!({ "include": [format!("/{}", "a".repeat(200))] }),
            "A pattern is at most 200 characters long.",
        ),
    ];
    for (plan, sentence) in refusals {
        let (status, answer) = running.send("owner acme", &path, Some(plan)).await;
        assert_eq!(
            (status.as_u16(), answer["message"].clone()),
            (400, json!(sentence))
        );
    }
    let crawls = running.rows("audits_crawls", "created_at").await;
    assert_eq!(crawls, Vec::<Value>::new());
}

#[tokio::test]
async fn a_paused_crawl_keeps_its_place_until_it_ends() {
    let running = start().await;
    let path = format!("POST /v1/projects/{PROJECT}/crawls");
    let first = running.done("owner acme", &path, Some(json!({}))).await;
    let id = first["id"].as_str().expect("an id");
    running
        .done("owner acme", &format!("POST /v1/crawls/{id}/pause"), None)
        .await;
    let other = format!("POST /v1/projects/{OTHER_PROJECT}/crawls");
    let (status, _) = running.send("owner acme", &other, Some(json!({}))).await;
    assert_eq!(status.as_u16(), 409, "a paused crawl holds the place");
    running
        .done("owner acme", &format!("POST /v1/crawls/{id}/resume"), None)
        .await;
    running.work().await;
    let (status, answer) = running.send("owner acme", &other, Some(json!({}))).await;
    assert_eq!(status.as_u16(), 201, "{answer}");
}

#[tokio::test]
async fn two_crawls_started_at_once_do_not_both_run() {
    let running = start().await;
    let one = format!("POST /v1/projects/{PROJECT}/crawls");
    let other = format!("POST /v1/projects/{OTHER_PROJECT}/crawls");
    let (first, second) = tokio::join!(
        running.send("owner acme", &one, Some(json!({}))),
        running.send("owner acme", &other, Some(json!({})))
    );
    let mut statuses = [first.0.as_u16(), second.0.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 409], "{} {}", first.1, second.1);
}

#[tokio::test]
async fn a_crawl_that_moves_into_a_busy_workspace_ends() {
    let running = start().await;
    let path = format!("POST /v1/projects/{PROJECT}/crawls");
    let first = running.done("owner acme", &path, Some(json!({}))).await;
    let plan = AuditsModule.data_plan().expect("a data plan");
    let [acme, birch] = two_workspaces().map(|workspace| workspace.id);
    let owner = running.database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    plan.relocate(running.context(), &txn, acme, birch)
        .await
        .expect("moved");
    txn.commit().await.expect("committed");
    let crawls = running.rows("audits_crawls", "created_at").await;
    assert_eq!(crawls[0]["state"], "paused", "it moves as paused");
    let second = running.done("owner acme", &path, Some(json!({}))).await;
    let txn = owner.txn().await.expect("a transaction");
    plan.relocate(running.context(), &txn, birch, acme)
        .await
        .expect("moved back");
    txn.commit().await.expect("committed");
    let crawls = running.rows("audits_crawls", "created_at").await;
    let of = |id: &Value| {
        let found = crawls.iter().find(|crawl| &crawl["id"] == id);
        found.expect("the crawl").clone()
    };
    let (moved, staying) = (of(&first["id"]), of(&second["id"]));
    assert_eq!(
        (&moved["state"], &staying["state"]),
        (&json!("failed"), &json!("running"))
    );
    assert_eq!(
        moved["message"],
        "The crawl ended when its workspace moved into one that had a crawl of its own."
    );
}

#[tokio::test]
async fn a_key_reads_but_does_not_crawl_and_the_demo_does_not_crawl() {
    let running = start().await;
    let path = format!("POST /v1/projects/{PROJECT}/crawls");
    let (status, _) = running.send("key acme", &path, Some(json!({}))).await;
    assert_eq!(status.as_u16(), 403);
    let (status, _) = running.send("owner birch", &path, Some(json!({}))).await;
    assert_eq!(status.as_u16(), 404);
    let missing = format!("GET /v1/crawls/{}", uuid::Uuid::from_u128(77));
    let (status, answer) = running.send("owner acme", &missing, None).await;
    assert_eq!(
        (status.as_u16(), answer["message"].clone()),
        (404, json!("Crawl not found."))
    );
}

/// The rows of an export, counted by table.
#[derive(Default)]
struct Counted(BTreeMap<String, usize>);

#[async_trait]
impl ExportSink for Counted {
    async fn row(&mut self, table: &TableName, _: Value) -> Result<(), PlanError> {
        *self.0.entry(table.as_str().to_owned()).or_default() += 1;
        Ok(())
    }
}

#[tokio::test]
async fn an_export_hands_over_every_row_of_the_workspace() {
    let running = start().await;
    let path = format!("POST /v1/projects/{PROJECT}/crawls");
    running.done("owner acme", &path, Some(json!({}))).await;
    running.work().await;
    let plan = AuditsModule.data_plan().expect("a data plan");
    let [acme, birch] = two_workspaces().map(|workspace| workspace.id);
    let owner = running.database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let mut rows = Counted::default();
    plan.export(running.context(), &txn, acme, &mut rows)
        .await
        .expect("exported");
    let mut none = Counted::default();
    plan.export(running.context(), &txn, birch, &mut none)
        .await
        .expect("exported");
    let tables = [
        "audits_crawls",
        "audits_issues",
        "audits_link_ideas",
        "audits_links",
        "audits_pages",
    ];
    for table in tables {
        let written = running.rows(table, "workspace_id").await.len();
        assert_eq!(rows.0.get(table).copied().unwrap_or(0), written, "{table}");
    }
    assert_eq!(rows.0["audits_pages"], 7);
    assert_eq!(none.0, BTreeMap::new());
}
