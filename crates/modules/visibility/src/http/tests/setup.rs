// SPDX-License-Identifier: Apache-2.0
//! Set-up research on recorded answers of a writing model: the draft, a refusal in words, the daily cap and the ledger.

use axum::http::{Method, StatusCode};
use ever_pinler_jobs::{JobEnd, JobHandler as _};
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use serde_json::{Value, json};

use super::Server;
use crate::VisibilityModule;
use crate::research::{SetupResearch, declared};
use crate::store::setups;

impl Server {
    /// Runs every queued job of set-up research, in order.
    async fn research(&self) {
        let cx = self.host.context(&VisibilityModule);
        for job in self.host.jobs() {
            SetupResearch
                .run(&cx, &job)
                .await
                .expect("the research ran");
        }
    }

    async fn start(&self, body: Value) -> (StatusCode, Value) {
        self.send(&self.owner, Method::POST, "/setup", Some(body))
            .await
    }

    async fn ledger(&self) -> Value {
        let path = "/cost?day=2026-03-02";
        let (status, cost) = self.send(&self.owner, Method::GET, path, None).await;
        assert_eq!(status, StatusCode::OK, "{cost}");
        cost
    }
}

#[tokio::test]
async fn recorded_answers_give_a_draft_and_save_nothing() {
    let server = super::server().await;
    let owner = &server.owner;
    let (status, none) = server.send(owner, Method::GET, "/setup", None).await;
    assert_eq!(
        (status, none["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("setup_not_started"))
    );

    let (status, queued) = server
        .start(json!({ "model": "ever.model.fake", "modelName": " fake-writer-2 " }))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{queued}");
    assert_eq!(
        (queued["state"].as_str(), queued["modelName"].as_str()),
        (Some("queued"), Some("fake-writer-2"))
    );
    server.research().await;

    let (status, done) = server.send(owner, Method::GET, "/setup", None).await;
    assert_eq!(
        (status, done["state"].as_str()),
        (StatusCode::OK, Some("done")),
        "{done}"
    );
    let draft = &done["draft"];
    assert_eq!(draft["brand"]["name"], "Acme Booking");
    assert_eq!(
        draft["brand"]["domains"],
        json!(["acme.example.com", "social.example.com/acme"])
    );
    assert_eq!(draft["competitors"].as_array().map(Vec::len), Some(2));
    assert_eq!(draft["personas"][0]["name"], "Salon owner");
    let prompts = draft["prompts"].as_array().expect("prompts");
    let branded = prompts
        .iter()
        .filter(|one| {
            one["text"]
                .as_str()
                .is_some_and(|text| text.contains("Acme"))
        })
        .count();
    assert_eq!((prompts.len(), branded), (6, 2), "two thirds name no brand");

    let asked = server.model.asked();
    assert_eq!(asked.len(), 1);
    let question = &asked[0].messages[1].content;
    assert!(
        question.contains("the part /salons of the site acme.example.com"),
        "{question}"
    );
    assert_eq!(asked[0].model.as_deref(), Some("fake-writer-2"));

    let (status, _) = server.send(owner, Method::GET, "/brand", None).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "the draft is no brand until a person saves it"
    );
    let (_, competitors) = server.send(owner, Method::GET, "/companies", None).await;
    assert_eq!(
        competitors.as_array().map(Vec::len),
        Some(1),
        "only the competitor that was there"
    );
}

#[tokio::test]
async fn a_refusal_is_shown_in_the_models_words() {
    let server = super::server().await;
    server.start(json!({ "model": "ever.model.fake" })).await;
    server.research().await;
    server.start(json!({ "model": "ever.model.fake" })).await;
    server.research().await;
    let (_, refused) = server
        .send(&server.owner, Method::GET, "/setup", None)
        .await;
    assert_eq!(refused["state"], "refused");
    assert_eq!(refused["message"], "I can't research this company.");
    assert_eq!(refused["draft"], Value::Null);
}

#[tokio::test]
async fn the_ledger_of_a_day_holds_every_call() {
    let server = super::server().await;
    let before = server.ledger().await;
    assert_eq!(
        before["total"]["calls"], 1,
        "the judge call the fixture made"
    );
    server.start(json!({ "model": "ever.model.fake" })).await;
    server.research().await;
    server.start(json!({ "model": "ever.model.fake" })).await;
    server.research().await;
    let after = server.ledger().await;
    let total = json!({
        "kind": "all",
        "calls": 3,
        "inputTokens": 1200 + 1800,
        "outputTokens": 300 + 2400,
        "priceMicros": 450,
    });
    assert_eq!(
        after["total"], total,
        "the draft, the refusal and the judge call"
    );
    let setup = json!({ "kind": "setup", "calls": 2, "inputTokens": 1800, "outputTokens": 2400, "priceMicros": 0 });
    assert_eq!(after["byKind"][1], setup, "{after}");
    let (status, _) = server
        .send(&server.owner, Method::GET, "/cost?day=March", None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn the_run_over_the_daily_cap_is_refused_with_its_time() {
    let server = super::server().await;
    for _ in 0..5 {
        let (status, _) = server.start(json!({ "model": "ever.model.fake" })).await;
        assert_eq!(status, StatusCode::ACCEPTED);
        server.research().await;
    }
    let (status, refused) = server.start(json!({ "model": "ever.model.fake" })).await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (StatusCode::TOO_MANY_REQUESTS, Some("daily_cap_reached"))
    );
    assert_eq!(refused["opensAt"], "2026-03-03T00:00:00.000Z");
    let (status, _) = server.start(json!({ "model": "not a plugin" })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn a_second_run_waits_for_the_one_under_way() {
    let server = super::server().await;
    let body = json!({ "model": "ever.model.fake" });
    let (status, _) = server.start(body.clone()).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (status, refused) = server.start(body.clone()).await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (StatusCode::CONFLICT, Some("setup_running"))
    );
    server.research().await;
    assert_eq!(server.model.asked().len(), 1, "one call is paid");
    let (status, _) = server.start(body).await;
    assert_eq!(status, StatusCode::ACCEPTED, "the first has ended");
}

#[tokio::test]
async fn another_workspace_starts_nothing() {
    let server = super::server().await;
    let stranger = operator_of(&two_workspaces()[1]);
    let body = json!({ "model": "ever.model.fake" });
    let (status, _) = server
        .send(&stranger, Method::POST, "/setup", Some(body))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(server.host.jobs().len(), 0);
}

#[tokio::test]
async fn the_writing_models_are_listed_with_whether_they_are_ready() {
    let server = super::server().await;
    let (status, models) = server
        .send(&server.owner, Method::GET, "/setup/models", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{models}");
    let models = models.as_array().expect("models");
    let fake = models.iter().find(|one| one["plugin"] == "ever.model.fake");
    let fake = fake.expect("the fake model");
    assert_eq!(fake["ready"], true, "{fake}");
    assert_ne!(fake["title"], "", "a name for people");
}

#[tokio::test]
async fn a_run_whose_server_stopped_ends_and_leaves_the_way_free() {
    assert!(
        declared().spends_money,
        "a call that was cut is told as ended, and never sent again"
    );
    let server = super::server().await;
    let body = json!({ "model": "ever.model.fake" });
    let (status, _) = server.start(body.clone()).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let job = server.host.jobs().remove(0);
    let run = job.record().expect("the job names its run");
    let txn = server.txn().await;
    let taken = setups::take(&txn, run, TEST_NOW).await.expect("a run");
    assert!(taken.is_some(), "the server stops while the model writes");
    txn.commit().await.expect("saved");

    let cx = server.host.context(&VisibilityModule);
    SetupResearch
        .ended(&cx, &job, &JobEnd::PastLimit)
        .await
        .expect("the end is written down");
    let (_, ended) = server
        .send(&server.owner, Method::GET, "/setup", None)
        .await;
    assert_eq!(ended["state"], "failed", "{ended}");
    assert_eq!(server.model.asked().len(), 0);
    let (status, _) = server.start(body).await;
    assert_eq!(status, StatusCode::ACCEPTED, "a new one starts");
}
