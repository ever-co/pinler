// SPDX-License-Identifier: Apache-2.0
//! The overview of a project: its figures equal what the stored answers themselves say, a filter narrows every figure at
//! once, the period before has as many days, and days that do not read are refused.

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::SystemIds;
use ever_pinler_test_utils::TEST_NOW;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};
use time::{Date, Duration};

use super::imports::{DAYS, first_day, ninety_days_imported};
use super::{Server, server, the_brand};
use crate::domain::days::is_named;
use crate::store::days::mark_stale;
use crate::tables::answers::answer;
use crate::tables::judged::verdict;

impl Server {
    async fn overview(&self, query: &str) -> (StatusCode, Value) {
        let path = format!("/overview{query}");
        self.send(&self.owner, Method::GET, &path, None).await
    }

    /// Ninety days of answers of two engines, read and counted, with a brand they name.
    pub(super) async fn ninety_days_counted() -> (Self, Uuid) {
        let (_, server, _) = ninety_days_imported().await;
        let brand = server.brand_company(the_brand()).await;
        while !server.rebuilds().await.is_empty() {
            server.read_turn().await;
        }
        while server.count_turn().await {}
        server.weeks_are_their_days().await;
        (server, brand)
    }

    /// Of the imported answers of an engine from one day to another: how many there are, and how many name the company.
    async fn told(&self, engine: Uuid, company: Uuid, from: Date, to: Date) -> (i64, i64) {
        let txn = self.txn().await;
        let conn = txn.conn();
        let answers = answer::Entity::find()
            .filter(answer::Column::EngineId.eq(engine))
            .filter(answer::Column::SlotId.is_null())
            .all(conn)
            .await
            .expect("answers");
        let of_days: Vec<Uuid> = answers
            .iter()
            .filter(|one| (from..=to).contains(&one.asked_at.date()))
            .map(|one| one.id)
            .collect();
        let named = verdict::Entity::find()
            .filter(verdict::Column::CompanyId.eq(company))
            .filter(verdict::Column::AnswerId.is_in(of_days.iter().copied()))
            .all(conn)
            .await
            .expect("verdicts");
        let named = named.iter().filter(|one| is_named(one.state)).count();
        let count = |count: usize| i64::try_from(count).unwrap_or_default();
        (count(of_days.len()), count(named))
    }
}

/// Two shares that differ by rounding only.
fn same(one: &Value, other: f64) -> bool {
    one.as_f64().is_some_and(|one| (one - other).abs() < 1e-9)
}

#[expect(clippy::cast_precision_loss, reason = "counts of a test")]
fn part(named: i64, of: i64) -> f64 {
    named as f64 / of as f64
}

#[tokio::test]
async fn the_overview_says_what_the_answers_of_its_days_say() {
    let (server, brand) = Server::ninety_days_counted().await;
    let last = (first_day() + Duration::days(DAYS - 1)).date();
    let from = last - Duration::days(29);
    let query = format!("?from={from}&to={last}");
    let (status, all) = server.overview(&query).await;
    assert_eq!(status, StatusCode::OK, "{all}");
    assert_eq!(all["period"]["answered"], 60, "two engines on thirty days");
    assert_eq!(all["period"]["planned"], 60);
    assert_eq!(
        (&all["before"]["from"], &all["before"]["to"]),
        (
            &json!((from - Duration::days(30)).to_string()),
            &json!((from - Duration::DAY).to_string())
        ),
        "as many days, right before"
    );
    assert_eq!(all["before"]["answered"], 60);
    let own = &all["companies"][0];
    assert_eq!((&own["id"], &own["own"]), (&json!(brand), &json!(true)));

    let engines = all["engines"].as_array().cloned().unwrap_or_default();
    assert_eq!(engines.len(), 2, "{engines:?}");
    let mut shares = Vec::new();
    let mut mentions = 0;
    for (place, engine) in engines.iter().enumerate() {
        let id: Uuid = engine["id"]
            .as_str()
            .and_then(|id| id.parse().ok())
            .expect("an engine");
        let (answers, named) = server.told(id, brand, from, last).await;
        assert_eq!(engine["answers"], answers);
        let share = part(named, answers);
        assert!(
            same(&own["byEngine"][place]["value"], share),
            "{} is not {share}",
            own["byEngine"][place]
        );
        shares.push(share);
        mentions += named;

        let route = engine["route"].as_str().expect("a route");
        let only = server.overview(&format!("{query}&engines={route}")).await.1;
        assert_eq!(
            only["period"]["answered"], answers,
            "the filter holds for every figure"
        );
        assert!(same(&only["companies"][0]["visibility"]["value"], share));
        assert_eq!(only["companies"][0]["mentions"], named);
    }
    let mean = shares.iter().sum::<f64>() / 2.0;
    assert!(
        same(&own["visibility"]["value"], mean),
        "every pair weighs the same"
    );
    assert_eq!(own["mentions"], mentions);
    assert_eq!(own["visibility"]["answers"], 60);
    assert_eq!(
        own["visibility"]["few"], true,
        "two pairs are too few to compare"
    );
    assert_eq!(own["visibility"]["changed"], false);
    assert_eq!(all["period"]["waitingDays"], 0);

    // An import or a new name of a company marks its days, and the figures say so until these are counted again.
    let txn = server.txn().await;
    let project = server.project;
    let days = [from, last, from - Duration::DAY];
    mark_stale(&txn, &SystemIds, project, days, TEST_NOW)
        .await
        .expect("marked");
    txn.commit().await.expect("committed");
    let (_, waiting) = server.overview(&query).await;
    assert_eq!(waiting["period"]["waitingDays"], 2);
    assert_eq!(waiting["before"]["waitingDays"], 1);
}

#[tokio::test]
async fn a_filter_of_a_country_or_a_tag_nobody_has_leaves_its_answers_only() {
    let (server, _) = Server::ninety_days_counted().await;
    let last = (first_day() + Duration::days(DAYS - 1)).date();
    let query = format!("?from={}&to={last}", first_day().date());
    let answered = |view: &Value| view["period"]["answered"].as_i64().unwrap_or_default();
    let (_, all) = server.overview(&query).await;
    let (_, germany) = server.overview(&format!("{query}&countries=de")).await;
    let (_, america) = server.overview(&format!("{query}&countries=US")).await;
    assert_eq!(answered(&all), 180);
    assert_eq!((answered(&germany), answered(&america)), (90, 90));
    let (status, none) = server.overview(&format!("{query}&tags=nobody")).await;
    assert_eq!(status, StatusCode::OK, "{none}");
    assert_eq!(answered(&none), 0);
    assert_eq!(none["period"]["coverage"], Value::Null);
    assert_eq!(none["companies"][0]["visibility"], Value::Null);
    for figure in ["visibility", "shareOfVoice", "position", "tone"] {
        assert_eq!(none["changeParts"][figure], Value::Null, "{figure}");
    }
}

#[tokio::test]
async fn days_and_ids_that_do_not_read_are_refused() {
    let server = server().await;
    for query in [
        "?from=2026-02-30",
        "?from=yesterday",
        "?from=2026-05-02&to=2026-05-01",
        "?from=2023-01-01&to=2026-01-01",
        "?days=0",
        "?days=1000",
    ] {
        let (status, refused) = server.overview(query).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
        assert_eq!(refused["code"], "invalid_period", "{query}");
    }
    let (status, refused) = server.overview("?prompts=one,two").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused["code"], "invalid_filter");
    let (status, empty) = server.overview("").await;
    assert_eq!(status, StatusCode::OK, "{empty}");
    let companies = empty["companies"].as_array().cloned().unwrap_or_default();
    assert!(
        companies.iter().all(|one| one["own"] == false),
        "no brand is set yet: {empty}"
    );
}

#[tokio::test]
async fn the_trend_has_a_point_a_day_and_over_ninety_days_a_point_a_week() {
    let (server, brand) = Server::ninety_days_counted().await;
    let last = (first_day() + Duration::days(DAYS - 1)).date();
    let trend = async |query: String| {
        let path = format!("/trend{query}");
        let (status, view) = server.send(&server.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{view}");
        view
    };
    let from = last - Duration::days(29);
    let month = trend(format!("?from={from}&to={last}")).await;
    assert_eq!(
        (&month["step"], &month["measure"]),
        (&json!("day"), &json!("visibility"))
    );
    let points = month["points"].as_array().cloned().unwrap_or_default();
    assert_eq!(points.len(), 30);
    assert!(
        points
            .iter()
            .all(|one| (&one["answers"], &one["keptPairs"]) == (&json!(2), &json!(0)))
    );
    assert_eq!(month["companies"][0]["id"], json!(brand));
    let values = month["companies"][0]["values"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mean = values.iter().filter_map(Value::as_f64).sum::<f64>() / 30.0;
    let (_, view) = server.overview(&format!("?from={from}&to={last}")).await;
    assert!(
        same(&view["companies"][0]["visibility"]["value"], mean),
        "with the same pairs every day, the days average to the headline"
    );

    let after = last + Duration::days(6);
    let stopped = trend(format!("?from={last}&to={after}")).await;
    let points = stopped["points"].as_array().cloned().unwrap_or_default();
    let kept: Vec<u64> = points
        .iter()
        .filter_map(|one| one["keptPairs"].as_u64())
        .collect();
    assert_eq!(
        kept,
        [0, 2, 2, 2, 2, 0, 0],
        "four days after the last answer; the third pair has an answer a day later that was never read"
    );
    let values = stopped["companies"][0]["values"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(
        values.iter().filter(|one| one.is_null()).count(),
        2,
        "then nothing stands for them"
    );

    let year = trend(format!(
        "?from={}&to={last}&measure=tone",
        last - Duration::days(364)
    ))
    .await;
    assert_eq!(
        (&year["step"], &year["measure"]),
        (&json!("week"), &json!("tone"))
    );
    assert_eq!(year["points"].as_array().map(Vec::len), Some(53));
}

#[tokio::test]
async fn the_trend_says_on_which_day_the_reading_of_the_answers_changed() {
    let (server, brand) = Server::ninety_days_counted().await;
    let today = TEST_NOW.date();
    let changed = async |days: i64| -> Vec<Value> {
        let from = today - Duration::days(days);
        let path = format!("/trend?from={from}&to={today}");
        let (status, view) = server.send(&server.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{view}");
        let points = view["points"].as_array().cloned().unwrap_or_default();
        points
            .into_iter()
            .map(|one| one["changed"].clone())
            .collect()
    };
    assert_eq!(
        changed(2).await,
        [json!([]), json!([]), json!(["names"])],
        "the brand came with its names today"
    );
    for domain in ["salon-desk.example.org", "salons.example.org"] {
        let (status, said) = server.mark(domain, Some(brand)).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{said}");
    }
    assert_eq!(changed(0).await, [json!(["names", "domains"])], "each once");
    let year = changed(364).await;
    let weeks: Vec<&Value> = year.iter().filter(|one| **one != json!([])).collect();
    assert_eq!(weeks, [&json!(["names", "domains"])], "in its week");
    assert_eq!(year.last(), Some(&json!(["names", "domains"])));
}
