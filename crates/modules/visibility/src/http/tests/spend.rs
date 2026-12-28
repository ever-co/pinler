// SPDX-License-Identifier: Apache-2.0
//! What the samples cost: the estimate the plugin gave before the question and what the supplier reported after it, and
//! the cost page of a month, which adds up to the slots, the answers and the ledger of the model calls.

use axum::http::{Method, StatusCode};
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};
use time::macros::date;
use uuid::Uuid;

use super::sampling::{Answering, choice};
use super::{Server, server_with_engine};
use crate::tables::answers::{answer, slot};
use crate::tables::kinds::SlotState;
use crate::tables::work::model_call;

fn left(price: &Value) -> u64 {
    price["leftMicros"].as_u64().unwrap_or_default()
}

#[tokio::test]
async fn a_recorded_answer_with_a_reported_cost_shows_both() {
    let server = server_with_engine(Answering::new(false)).await;
    server.choose(&[choice("test-search", 1, true)]).await;
    let (status, before) = server.price().await;
    assert_eq!(status, StatusCode::OK, "{before}");
    let total = before["totalMicros"].as_u64().unwrap_or_default();
    let (status, run) = server.run(total).await;
    assert_eq!(status, StatusCode::CREATED, "{run}");
    let added = run["slots"][0]["id"].as_str();
    let id: Uuid = added.and_then(|id| id.parse().ok()).expect("a slot");
    assert_eq!(
        run["slots"][0]["reportedCostMicros"],
        Value::Null,
        "nothing is reported before the answer"
    );

    server.sample(id).await.expect("asked");
    let listed = server.listed_slots().await;
    let asked = listed.iter().find(|one| one["id"] == id.to_string());
    let asked = asked.expect("listed");
    assert_eq!(
        (
            &asked["state"],
            &asked["priceMicros"],
            &asked["reportedCostMicros"]
        ),
        (&json!("answered"), &json!(20_000), &json!(18_000)),
        "the estimate and what the supplier reported, side by side"
    );
    let (_, after) = server.price().await;
    assert_eq!(
        left(&before) - left(&after),
        18_000,
        "the month counts what the supplier reported, not the estimate"
    );
}

impl Server {
    pub(super) async fn spend(&self, month: Option<&str>) -> (StatusCode, Value) {
        let path = month.map_or_else(
            || "/spend".to_owned(),
            |month| format!("/spend?month={month}"),
        );
        self.send(&self.owner, Method::GET, &path, None).await
    }

    /// Runs the prompt now on each engine of the project and answers every slot.
    pub(super) async fn run_and_answer(&self) {
        let (_, price) = self.price().await;
        let total = price["totalMicros"].as_u64().unwrap_or_default();
        let (status, run) = self.run(total).await;
        assert_eq!(status, StatusCode::CREATED, "{run}");
        let added = run["slots"].as_array().cloned().unwrap_or_default();
        for one in added {
            let id: Uuid = one["id"]
                .as_str()
                .and_then(|id| id.parse().ok())
                .expect("a slot");
            self.sample(id).await.expect("asked");
        }
    }

    /// What March 2026 cost, read from the records themselves: each asked slot at its reported cost, else its estimate,
    /// and the priced model calls of the ledger.
    async fn records_of_march(&self) -> (i64, i64) {
        let txn = self
            .database
            .owner()
            .await
            .txn()
            .await
            .expect("a transaction");
        let conn = txn.conn();
        let of_project = slot::Column::ProjectId.eq(self.project);
        let slots = slot::Entity::find()
            .filter(of_project)
            .all(conn)
            .await
            .expect("slots");
        let answers = answer::Entity::find()
            .filter(answer::Column::ProjectId.eq(self.project))
            .all(conn)
            .await
            .expect("answers");
        let calls = model_call::Entity::find()
            .filter(model_call::Column::ProjectId.eq(self.project))
            .all(conn)
            .await
            .expect("the ledger");
        let in_march =
            |day: time::Date| day >= date!(2026 - 03 - 01) && day < date!(2026 - 04 - 01);
        let asked = slots.iter().filter(|one| {
            let went_out = matches!(
                one.state,
                SlotState::Running
                    | SlotState::Answered
                    | SlotState::Refused
                    | SlotState::Empty
                    | SlotState::Failed
            );
            went_out && in_march(one.updated_at.date())
        });
        let samples = asked
            .map(|one| {
                let brought = answers.iter().find(|answer| answer.slot_id == Some(one.id));
                let reported = brought.and_then(|answer| answer.reported_cost);
                reported.or(one.price_estimate).unwrap_or(0)
            })
            .sum();
        let ledger = calls
            .iter()
            .filter(|call| in_march(call.day))
            .filter_map(|call| call.price_micros)
            .sum();
        (samples, ledger)
    }
}

fn row<'a>(spend: &'a Value, route: &str) -> &'a Value {
    let rows = spend["rows"].as_array();
    let found = rows.and_then(|rows| rows.iter().find(|one| one["route"] == route));
    found.unwrap_or(&Value::Null)
}

#[tokio::test]
async fn the_cost_page_of_a_month_equals_the_records_and_the_ledger() {
    let server = server_with_engine(Answering::new(false)).await;
    let engines = [
        choice("test-search", 1, true),
        choice("test-model", 1, true),
    ];
    server.choose(&engines).await;
    server.run_and_answer().await;

    let (status, spend) = server.spend(None).await;
    assert_eq!(status, StatusCode::OK, "{spend}");
    assert_eq!(spend["month"], "2026-03", "this month when none is given");
    let search = row(&spend, "test-search");
    assert_eq!(
        (
            &search["prompt"],
            &search["samples"],
            &search["estimateMicros"],
            &search["reportedSamples"],
            &search["reportedMicros"],
            &search["countedMicros"]
        ),
        (
            &json!("Best salon booking app"),
            &json!(1),
            &json!(20_000),
            &json!(1),
            &json!(18_000),
            &json!(18_000)
        ),
        "{spend}"
    );
    let model = row(&spend, "test-model");
    assert_eq!(
        (
            &model["estimateMicros"],
            &model["reportedSamples"],
            &model["reportedMicros"],
            &model["countedMicros"]
        ),
        (&json!(10_000), &json!(0), &json!(0), &json!(10_000)),
        "a supplier that reports nothing counts the estimate"
    );
    assert_eq!(
        spend["rows"].as_array().map(Vec::len),
        Some(3),
        "with the sample of the set-up"
    );

    let (samples, ledger) = server.records_of_march().await;
    let rows = spend["rows"].as_array().cloned().unwrap_or_default();
    let counted: Vec<i64> = rows
        .iter()
        .filter_map(|one| one["countedMicros"].as_i64())
        .collect();
    assert_eq!(
        counted.iter().sum::<i64>(),
        samples,
        "the rows add up to the slots and their answers"
    );
    assert_eq!(spend["samplesMicros"], samples);
    assert_eq!(
        spend["callsMicros"], ledger,
        "the model calls equal the ledger"
    );
    assert!(
        ledger > 0,
        "the judge's reading of the set-up is in the ledger"
    );
    assert_eq!(spend["totalMicros"], samples + ledger);
    let (_, day) = server
        .send(&server.owner, Method::GET, "/cost?day=2026-03-02", None)
        .await;
    assert_eq!(
        day["total"]["priceMicros"], ledger,
        "the day of the ledger holds every call of the month"
    );

    let (status, before) = server.spend(Some("2026-02")).await;
    assert_eq!(status, StatusCode::OK, "{before}");
    assert_eq!(
        (&before["rows"], &before["totalMicros"]),
        (&json!([]), &json!(0)),
        "a month without samples or calls"
    );
    let (status, wrong) = server.spend(Some("March")).await;
    assert_eq!(
        (status, &wrong["code"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!("invalid_month"))
    );
}
