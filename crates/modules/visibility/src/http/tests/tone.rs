// SPDX-License-Identifier: Apache-2.0
//! How answers speak of the brand: the score of the overview, and passages that stand in the answers they name.

use axum::http::{Method, StatusCode};
use sea_orm::entity::prelude::*;
use serde_json::Value;
use time::Duration;

use super::Server;
use super::imports::{DAYS, first_day};
use crate::tables::answers::answer;
use crate::tables::kinds::Tone;
use crate::tables::setup::prompt;

#[tokio::test]
async fn a_prompt_and_its_translation_give_one_passage_of_a_tone() {
    let (server, brand) = Server::ninety_days_counted().await;
    server.speak(brand, &[Some(Tone::Positive); 20]).await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let path = format!("/tone?to={last}&days={DAYS}");
    let quoted = async || -> Vec<Uuid> {
        let (status, found) = server.send(&server.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        let quotes = found["quotes"].as_array().cloned().unwrap_or_default();
        let prompts = quotes.iter().filter_map(|quote| quote["promptId"].as_str());
        prompts.filter_map(|id| id.parse().ok()).collect()
    };
    let asked = quoted().await;
    assert_eq!(asked.len(), 2, "one from each prompt");
    let txn = server.txn().await;
    let made_of = prompt::Entity::update_many()
        .col_expr(prompt::Column::ParentId, Expr::value(asked[0]))
        .filter(prompt::Column::Id.eq(asked[1]))
        .exec(txn.conn())
        .await;
    made_of.expect("a translation");
    txn.commit().await.expect("committed");
    assert_eq!(quoted().await.len(), 1, "both ask the same");
}

#[tokio::test]
async fn the_tone_is_the_overviews_and_each_quote_stands_in_its_answer() {
    let (server, brand) = Server::ninety_days_counted().await;
    let given = [
        Tone::Positive,
        Tone::Negative,
        Tone::Mixed,
        Tone::Positive,
        Tone::Neutral,
    ];
    server.speak(brand, &given.map(Some)).await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let query = format!("?to={last}&days={DAYS}");
    let read = async |path: &str| -> Value {
        let path = format!("{path}{query}");
        let (status, found) = server.send(&server.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        found
    };
    let found = read("/tone").await;
    let overview = read("/overview").await;
    let own = overview["companies"].as_array().expect("companies");
    let own = own
        .iter()
        .find(|one| one["own"] == true)
        .expect("the brand");
    assert_eq!(found["tone"], own["tone"]);
    let split = |view: &Value| -> i64 {
        ["positive", "neutral", "mixed", "negative"]
            .iter()
            .filter_map(|tone| view["split"][tone].as_i64())
            .sum()
    };
    let engines = found["engines"].as_array().expect("engines");
    assert_eq!(split(&found), 5, "{found}");
    assert_eq!(engines.iter().map(split).sum::<i64>(), split(&found));

    let quotes = found["quotes"].as_array().expect("quotes");
    assert!(!quotes.is_empty(), "the judge marked passages");
    let txn = server.txn().await;
    for quote in quotes {
        let id: Uuid = quote["answerId"]
            .as_str()
            .and_then(|id| id.parse().ok())
            .expect("an id");
        let stored = answer::Entity::find_by_id(id).one(txn.conn()).await;
        let stored = stored.expect("answers").expect("the quoted answer");
        let marked = quote["excerpt"]["marked"].as_str().unwrap_or_default();
        assert!(
            !marked.is_empty() && stored.text.contains(marked),
            "{quote}"
        );
    }
}
