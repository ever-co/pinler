// SPDX-License-Identifier: Apache-2.0
//! What engines searched for: an engine that hides its searches is not one that searches for nothing.

use axum::http::{Method, StatusCode};
use sea_orm::ConnectionTrait as _;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use serde_json::{Value, json};
use time::Duration;

use super::Server;
use super::imports::{DAYS, first_day, ninety_days_imported};
use crate::migrations::SEARCHES_AS_BEFORE;
use crate::tables::days::day_search;

impl Server {
    /// The one phrase of the last thirty days: its answers, those read for the brand, and the share that names it.
    async fn the_phrase(&self) -> [Value; 3] {
        let last = first_day().date() + Duration::days(DAYS - 1);
        let path = format!("/searches?to={last}&days=30");
        let (status, found) = self.send(&self.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        ["answers", "read", "brandRate"].map(|field| found["phrases"][0][field].clone())
    }
}

#[tokio::test]
async fn a_phrase_has_no_share_until_its_answers_are_read_for_a_brand() {
    let (_, server, _) = ninety_days_imported().await;
    while server.count_turn().await {}
    let nobody_looked = [json!(30), json!(0), Value::Null];
    assert_eq!(server.the_phrase().await, nobody_looked);
}

#[tokio::test]
async fn the_days_from_before_say_how_many_of_their_answers_were_read() {
    let (server, _) = Server::ninety_days_counted().await;
    let txn = server.txn().await;
    let none = day_search::Entity::update_many()
        .col_expr(day_search::Column::AnswersRead, Expr::value(0))
        .col_expr(day_search::Column::AnswersNamingBrand, Expr::value(0))
        .filter(day_search::Column::ProjectId.eq(server.project))
        .exec(txn.conn())
        .await;
    none.expect("counts");
    txn.commit().await.expect("committed");
    assert_eq!(server.the_phrase().await[1], json!(0));
    let txn = server.database.owner().await.txn().await;
    let txn = txn.expect("a transaction");
    for statement in SEARCHES_AS_BEFORE {
        let filled = txn.conn().execute_unprepared(statement).await;
        filled.expect("a statement of the migration");
    }
    txn.commit().await.expect("committed");
    let read = [json!(30), json!(30), json!(0.0)];
    assert_eq!(server.the_phrase().await, read);
}

#[tokio::test]
async fn the_searches_are_counted_by_phrase_and_a_hiding_engine_says_so() {
    let (server, _) = Server::ninety_days_counted().await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let read = async |query: &str| -> Value {
        let path = format!("/searches?to={last}&days=30{query}");
        let (status, found) = server.send(&server.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        found
    };
    let found = read("").await;
    let engine = |route: &str| -> Value {
        let engines = found["engines"].as_array().cloned().unwrap_or_default();
        let engine = engines.into_iter().find(|one| one["route"] == route);
        engine.unwrap_or_else(|| panic!("{route} has answers: {found}"))
    };
    let shows = engine("search-overview");
    assert_eq!((&shows["shown"], &shows["hidden"]), (&json!(30), &json!(0)));
    let hides = engine("chat-app");
    assert_eq!((&hides["shown"], &hides["hidden"]), (&json!(0), &json!(30)));
    assert_eq!(found["allPhrases"], 1, "{found}");
    assert_eq!(
        found["phrases"],
        json!([{ "phrase": "salon buchungssoftware", "answers": 30, "prompts": 1, "read": 30, "namingBrand": 30, "brandRate": 1.0 }])
    );
    assert_eq!(
        found["added"],
        json!([{ "word": "buchungssoftware", "prompts": 1 }])
    );
    let left_out =
        json!([{ "word": "software", "prompts": 1 }, { "word": "terminbuchung", "prompts": 1 }]);
    assert_eq!(found["leftOut"], left_out);
    let one = read("&engines=chat-app").await;
    assert_eq!(one["phrases"], json!([]), "that engine shows none: {one}");
}
