// SPDX-License-Identifier: Apache-2.0
//! What the engines say again and again: every passage is counted once, and every example stands in its answer.

use axum::http::{Method, StatusCode};
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};
use time::Duration;

use super::imports::{DAYS, first_day};
use super::{Server, server};
use crate::tables::answers::answer;

#[tokio::test]
async fn a_statement_counts_the_answers_that_make_it_and_shows_some() {
    let (server, _) = Server::ninety_days_counted().await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let path = format!("/statements?to={last}&days={DAYS}");
    let (status, found) = server.send(&server.owner, Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    let statements = found["statements"].as_array().expect("statements");
    assert!(!statements.is_empty(), "{found}");
    let count = |value: &Value| value.as_u64().unwrap_or_default();
    let made: u64 = statements.iter().map(|one| count(&one["answers"])).sum();
    assert_eq!(made + count(&found["alone"]), count(&found["read"]));
    let txn = server.txn().await;
    for statement in statements {
        assert!(count(&statement["answers"]) >= 2, "{statement}");
        assert_ne!(statement["routes"], json!([]), "{statement}");
        for example in statement["examples"].as_array().expect("examples") {
            let id: Uuid = example["answerId"]
                .as_str()
                .and_then(|id| id.parse().ok())
                .expect("an id");
            let stored = answer::Entity::find_by_id(id).one(txn.conn()).await;
            let stored = stored.expect("answers").expect("the answer");
            let said = example["text"].as_str().unwrap_or_default();
            assert!(!said.is_empty() && stored.text.contains(said), "{example}");
        }
    }
}

#[tokio::test]
async fn without_a_brand_nothing_is_said_of_it() {
    let server = server().await;
    let (status, found) = server
        .send(&server.owner, Method::GET, "/statements", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(found["read"], 0, "{found}");
}
