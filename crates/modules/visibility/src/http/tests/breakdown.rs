// SPDX-License-Identifier: Apache-2.0
//! The rows by prompt, tag, market and engine: each equals the overview with a filter of its key, and a row nobody has
//! read stands last.

use axum::http::{Method, StatusCode};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder as _, QuerySelect as _};
use serde_json::{Value, json};
use time::Duration;

use super::Server;
use super::imports::{DAYS, first_day};
use crate::tables::answers::answer;
use crate::tables::judged::verdict;
use crate::tables::kinds::{AnswerSource, MentionState};

impl Server {
    async fn figures(&self, part: &str, query: &str) -> Value {
        let path = format!("/{part}{query}");
        let (status, found) = self.send(&self.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        found
    }
}

/// The points of a line in millionths, for two ways of adding them up.
fn near(values: &Value) -> Vec<Option<f64>> {
    let values = values.as_array().expect("points");
    let near = |value: &Value| value.as_f64().map(|value| (value * 1e6).round());
    values.iter().map(near).collect()
}

#[tokio::test]
async fn every_row_equals_the_overview_with_a_filter_of_its_key() {
    let (server, _) = Server::ninety_days_counted().await;
    let last = first_day().date() + Duration::days(DAYS - 1);
    let days = format!("?to={last}&days=30");
    for (by, filter, rows) in [
        ("prompt", "prompts", 2),
        ("country", "countries", 2),
        ("engine", "engines", 2),
        ("tag", "tags", 1),
    ] {
        let found = server
            .figures("breakdown", &format!("{days}&by={by}"))
            .await;
        let listed = found["rows"].as_array().cloned().unwrap_or_default();
        assert_eq!(listed.len(), rows, "{by}: {found}");
        assert_eq!(found["points"].as_array().map(Vec::len), Some(30));
        for row in listed {
            let key = row["key"].as_str().expect("a key");
            let only = server
                .figures("overview", &format!("{days}&{filter}={key}"))
                .await;
            let brand = &only["companies"][0];
            for figure in ["visibility", "shareOfVoice", "position", "tone"] {
                assert_eq!(row[figure], brand[figure], "{figure} of {by} {key}");
            }
            assert_eq!(row["answers"], only["period"]["answered"]);
            let chart = server
                .figures("trend", &format!("{days}&{filter}={key}"))
                .await;
            assert_eq!(chart["companies"][0]["own"], true);
            assert_eq!(
                near(&row["values"]),
                near(&chart["companies"][0]["values"]),
                "the points of {by} {key}"
            );
        }
    }
    let none = server
        .figures("breakdown", &format!("{days}&by=tag&tags=nobody"))
        .await;
    assert_eq!(none["rows"], json!([]), "no prompt has that tag");
}

#[tokio::test]
async fn a_market_nobody_has_read_stands_below_one_that_never_names_the_brand() {
    let (server, brand) = Server::ninety_days_counted().await;
    let txn = server.txn().await;
    let last_day = answer::Entity::find()
        .filter(answer::Column::ProjectId.eq(server.project))
        .filter(answer::Column::Source.eq(AnswerSource::Imported))
        .order_by_desc(answer::Column::ReceivedAt)
        .limit(2)
        .all(txn.conn())
        .await
        .expect("answers");
    for one in &last_day {
        let of_answer = verdict::Column::AnswerId.eq(one.id);
        if one.country == "DE" {
            let gone = verdict::Entity::delete_many().filter(of_answer);
            gone.exec(txn.conn()).await.expect("nobody read it");
            continue;
        }
        let ruled = verdict::Entity::find()
            .filter(of_answer)
            .filter(verdict::Column::CompanyId.eq(brand))
            .one(txn.conn())
            .await
            .expect("verdicts")
            .expect("a verdict");
        let not_named = verdict::ActiveModel {
            state: Set(MentionState::NotNamed),
            position: Set(None),
            ..ruled.into()
        };
        not_named.update(txn.conn()).await.expect("not named");
    }
    let changed: Vec<Uuid> = last_day.iter().map(|one| one.id).collect();
    server.saved_and_counted(txn, &changed).await;

    let last = first_day().date() + Duration::days(DAYS - 1);
    let found = server
        .figures("breakdown", &format!("?from={last}&to={last}&by=country"))
        .await;
    let rows = found["rows"].as_array().cloned().unwrap_or_default();
    let rows: Vec<(&Value, &Value)> = rows
        .iter()
        .map(|row| (&row["key"], &row["visibility"]["value"]))
        .collect();
    assert_eq!(
        rows,
        [(&json!("US"), &json!(0.0)), (&json!("DE"), &Value::Null)]
    );
}
