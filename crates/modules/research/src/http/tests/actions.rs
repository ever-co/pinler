// SPDX-License-Identifier: Apache-2.0
//! The action plan: what completed runs advised, and what a person may record about it.

use axum::http::{Method, StatusCode};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use ever_pinler_workspaces_api::KeyScope;
use serde_json::{Value, json};
use time::Duration;
use uuid::Uuid;

use super::{ELSEWHERE, Server, key_of, measure, server};

const ACTIONS: &str = "/v1/projects/01955000-0000-7000-8000-00000000c0fe/actions";

fn refused((status, body): (StatusCode, Value)) -> (StatusCode, String) {
    let sentence = body["message"].as_str().unwrap_or_default();
    (status, sentence.to_owned())
}

fn conflict(sentence: &str) -> (StatusCode, String) {
    (StatusCode::CONFLICT, sentence.to_owned())
}

impl Server {
    async fn plan(&self) -> Vec<Value> {
        let (status, listed) = self.send(Method::GET, ACTIONS, None).await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        listed.as_array().cloned().unwrap_or_default()
    }

    async fn decide(&self, action: &Value, patch: Value) -> (StatusCode, Value) {
        let id = action["id"].as_str().unwrap_or_default();
        let address = format!("{ACTIONS}/{id}");
        self.send(Method::PATCH, &address, Some(patch)).await
    }

    /// A run of the measure that has completed.
    async fn measured(&self, term: &str) -> Value {
        let run = self.start(measure(1, term)).await;
        self.collect(&run).await.expect("the run is collected");
        assert_eq!(self.read(&run).await["status"], "completed");
        self.host.clock().advance(Duration::minutes(5));
        run
    }
}

#[tokio::test]
async fn the_plan_shows_urgent_work_first_and_then_the_newest() {
    let server = server().await;
    assert_eq!(server.plan().await, Vec::<Value>::new());
    let first = server.measured("espresso beans").await;
    let second = server.measured("harbor cafe").await;
    let plan = server.plan().await;
    let order: Vec<_> = plan
        .iter()
        .map(|action| (action["priority"].clone(), action["runId"].clone()))
        .collect();
    let expected = [
        (json!("high"), second["id"].clone()),
        (json!("high"), first["id"].clone()),
        (json!("medium"), second["id"].clone()),
        (json!("medium"), first["id"].clone()),
    ];
    assert_eq!(order, expected);
    let advice = &plan[2];
    assert_eq!(advice["title"], "Name the roast");
    assert_eq!(advice["reason"], "The term is searched with it.");
    assert_eq!(advice["evidence"], json!([0, 1]));
    assert_eq!(advice["ordinal"], 1);
    assert_eq!(advice["status"], "open");
    for empty in ["owner", "externalRef", "verificationRunId"] {
        assert_eq!(advice[empty], Value::Null, "{empty}");
    }
    let paged = format!("{ACTIONS}?limit=1&offset=2");
    let (_, page) = server.send(Method::GET, &paged, None).await;
    assert_eq!(page, json!([advice]));
}

#[tokio::test]
async fn a_decision_changes_what_it_names_and_null_clears_it() {
    let server = server().await;
    server.measured("espresso beans").await;
    let action = server.plan().await.remove(0);
    let decided = json!({ "status": "in_progress", "priority": "low", "owner": "Mia", "externalRef": "https://tracker.example.com/12" });
    let (status, saved) = server.decide(&action, decided).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["status"], "in_progress");
    assert_eq!(saved["priority"], "low");
    assert_eq!(saved["owner"], "Mia");
    assert_eq!(saved["externalRef"], "https://tracker.example.com/12");
    assert_eq!(saved["title"], action["title"]);
    assert_ne!(saved["updatedAt"], action["updatedAt"]);
    let (_, cleared) = server.decide(&action, json!({ "owner": null })).await;
    assert_eq!(cleared["owner"], Value::Null);
    assert_eq!(cleared["externalRef"], saved["externalRef"]);
    assert_eq!(cleared["status"], "in_progress");
    assert_eq!(server.plan().await.pop(), Some(cleared));

    let empty = refused(server.decide(&action, json!({})).await);
    let sentence = "Provide at least one action update.".to_owned();
    assert_eq!(empty, (StatusCode::BAD_REQUEST, sentence));
    for wrong in [
        json!({ "status": "done" }),
        json!({ "status": null }),
        json!({ "owner": "" }),
        json!({ "title": "Mine" }),
    ] {
        let (status, _) = server.decide(&action, wrong.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
    }
}

#[tokio::test]
async fn work_is_not_verified_by_its_own_word_or_by_another_measurement() {
    let server = server().await;
    let before = server.measured("espresso beans").await;
    let advised = server.measured("espresso beans").await;
    let plan = server.plan().await;
    let action = plan.iter().find(|one| one["runId"] == advised["id"]);
    let action = action.expect("the action of the second run").clone();
    let other = server.measured("harbor cafe").await;
    let waiting = server.start(measure(1, "espresso beans")).await;

    let needs_run = "A later completed measurement is required to verify an action.";
    let answer = server.decide(&action, json!({ "status": "verified" }));
    assert_eq!(refused(answer.await), conflict(needs_run));
    let not_later =
        "Verification requires a later completed run with the same measurement settings.";
    for run in [&before, &advised, &other, &waiting] {
        let patch = json!({ "status": "verified", "verificationRunId": run["id"] });
        let answer = server.decide(&action, patch).await;
        assert_eq!(refused(answer), conflict(not_later), "{run}");
    }
    let patch = json!({ "status": "verified", "verificationRunId": Uuid::from_u128(1) });
    let answer = refused(server.decide(&action, patch).await);
    let not_found = "Verification run was not found.".to_owned();
    assert_eq!(answer, (StatusCode::NOT_FOUND, not_found));
}

#[tokio::test]
async fn work_is_verified_with_a_later_run_of_the_same_measurement() {
    let server = server().await;
    server.measured("espresso beans").await;
    let action = server.plan().await.remove(0);
    let later = server.measured("espresso beans").await;
    let patch = json!({ "status": "verified", "verificationRunId": later["id"] });
    let (status, saved) = server.decide(&action, patch).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["status"], "verified");
    assert_eq!(saved["verificationRunId"], later["id"]);

    let needs_run = "A later completed measurement is required to verify an action.";
    let answer = server.decide(&action, json!({ "verificationRunId": null }));
    assert_eq!(refused(answer.await), conflict(needs_run));
    let patch = json!({ "status": "open", "verificationRunId": null });
    let (status, reopened) = server.decide(&action, patch).await;
    assert_eq!(status, StatusCode::OK, "{reopened}");
    assert_eq!(reopened["verificationRunId"], Value::Null);
}

#[tokio::test]
async fn an_action_stays_in_its_project_and_a_key_only_reads_it() {
    let server = server().await;
    server.measured("espresso beans").await;
    let action = server.plan().await.remove(0);
    let missing = json!({ "id": Uuid::from_u128(2) });
    let answer = refused(
        server
            .decide(&missing, json!({ "status": "dismissed" }))
            .await,
    );
    let not_found = "Action was not found.".to_owned();
    assert_eq!(answer, (StatusCode::NOT_FOUND, not_found));

    let [acme, other] = two_workspaces();
    let id = action["id"].as_str().unwrap_or_default();
    let elsewhere = format!("/v1/projects/{ELSEWHERE}/actions/{id}");
    let patch = Some(json!({ "status": "dismissed" }));
    let stranger = operator_of(&other);
    let answer = server.guarded(&stranger, Method::PATCH, &elsewhere, patch.clone());
    assert_eq!(answer.await.0, StatusCode::NOT_FOUND);

    let reader = key_of(&acme, KeyScope::Read);
    let (status, _) = server.guarded(&reader, Method::GET, ACTIONS, None).await;
    assert_eq!(status, StatusCode::OK);
    let own = format!("{ACTIONS}/{id}");
    let (status, _) = server.guarded(&reader, Method::PATCH, &own, patch).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
