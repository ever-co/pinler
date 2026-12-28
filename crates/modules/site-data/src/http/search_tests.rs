// SPDX-License-Identifier: Apache-2.0
//! The search performance and the movers of a project on a fixed set of rows whose figures are worked out by hand.
//!
//! The week of 2026-02-23 (a Monday) to 2026-03-01 holds four rows and three totals; the week before holds one row.
//! The totals hold 4 clicks and 50 impressions of queries the source hid. 2026-02-25 was not read, 2026-02-27 was cut
//! and 2026-02-28 may still change.

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};
use time::Date;
use time::macros::date;

use super::tests::{COVERING, SOURCE, Server, sample_server};
use crate::tables::days::{day_state, search_day, search_total};
use crate::tables::kinds::{Data, DayState};

const WEEK: &str = "from=2026-02-23&to=2026-03-01";

struct Row {
    day: Date,
    query: &'static str,
    page: &'static str,
    device: &'static str,
    clicks: i32,
    impressions: i32,
    position: f64,
}

const ROWS: [Row; 5] = [
    Row {
        day: date!(2026 - 02 - 23),
        query: "example shoes",
        page: "https://example.com/shoes",
        device: "desktop",
        clicks: 10,
        impressions: 100,
        position: 2.0,
    },
    Row {
        day: date!(2026 - 02 - 23),
        query: "red boots",
        page: "https://example.com/boots",
        device: "desktop",
        clicks: 5,
        impressions: 200,
        position: 8.0,
    },
    Row {
        day: date!(2026 - 03 - 01),
        query: "exampleshop login",
        page: "https://example.com/login",
        device: "desktop",
        clicks: 20,
        impressions: 50,
        position: 1.0,
    },
    Row {
        day: date!(2026 - 03 - 01),
        query: "red boots",
        page: "https://example.com/boots",
        device: "mobile",
        clicks: 5,
        impressions: 300,
        position: 6.0,
    },
    Row {
        day: date!(2026 - 02 - 16),
        query: "example shoes",
        page: "https://example.com/shoes",
        device: "desktop",
        clicks: 4,
        impressions: 80,
        position: 3.0,
    },
];

/// Day, device, clicks, impressions and the position sum of each total.
const TOTALS: [(Date, &str, i64, i64, f64); 4] = [
    (date!(2026 - 02 - 23), "desktop", 18, 330, 1_900.0),
    (date!(2026 - 03 - 01), "desktop", 20, 50, 50.0),
    (date!(2026 - 03 - 01), "mobile", 6, 320, 1_900.0),
    (date!(2026 - 02 - 16), "desktop", 4, 80, 240.0),
];

async fn txn(server: &Server) -> TenantTxn {
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let app = server.database.app().await;
    app.tenant_txn(&scope).await.expect("a transaction")
}

/// The fixed set, under a connection of the made-up source.
async fn filled() -> Server {
    let server = sample_server().await;
    let (status, made) = server.connect(SOURCE, COVERING).await;
    assert_eq!(status, StatusCode::OK, "{made}");
    let connection: Uuid = made["id"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .expect("an id");
    let workspace = two_workspaces()[0].id.uuid();
    let txn = txn(&server).await;
    for row in &ROWS {
        search_day::ActiveModel {
            id: Set(SystemIds.next()),
            project_id: Set(server.project),
            connection_id: Set(connection),
            day: Set(row.day),
            search_type: Set("web".to_owned()),
            query: Set(row.query.to_owned()),
            page: Set(row.page.to_owned()),
            country: Set("USA".to_owned()),
            device: Set(row.device.to_owned()),
            clicks: Set(i64::from(row.clicks)),
            impressions: Set(i64::from(row.impressions)),
            position_sum: Set(row.position * f64::from(row.impressions)),
            workspace_id: Set(workspace),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        }
        .insert(txn.conn())
        .await
        .expect("a row");
    }
    for (day, device, clicks, impressions, position_sum) in TOTALS {
        search_total::ActiveModel {
            id: Set(SystemIds.next()),
            project_id: Set(server.project),
            connection_id: Set(connection),
            day: Set(day),
            search_type: Set("web".to_owned()),
            country: Set("USA".to_owned()),
            device: Set(device.to_owned()),
            clicks: Set(clicks),
            impressions: Set(impressions),
            position_sum: Set(position_sum),
            workspace_id: Set(workspace),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        }
        .insert(txn.conn())
        .await
        .expect("a total");
    }
    let marks = [
        (date!(2026 - 02 - 23), DayState::Read, true),
        (date!(2026 - 02 - 24), DayState::Empty, true),
        (date!(2026 - 02 - 26), DayState::Read, true),
        (date!(2026 - 02 - 27), DayState::Cut, true),
        (date!(2026 - 02 - 28), DayState::Read, false),
        (date!(2026 - 03 - 01), DayState::Read, true),
        (date!(2026 - 02 - 16), DayState::Read, true),
    ];
    for (day, state, settled) in marks {
        day_state::ActiveModel {
            id: Set(SystemIds.next()),
            connection_id: Set(connection),
            data: Set(Data::Search),
            day: Set(day),
            state: Set(state),
            settled: Set(settled),
            row_count: Set(1),
            attempts: Set(1),
            read_at: Set(Some(TEST_NOW)),
            reason: Set(None),
            workspace_id: Set(workspace),
            created_at: Set(TEST_NOW),
            updated_at: Set(TEST_NOW),
        }
        .insert(txn.conn())
        .await
        .expect("a day");
    }
    txn.commit().await.expect("kept");
    server
}

async fn search(server: &Server, asked: &str) -> (StatusCode, Value) {
    server
        .send(Method::GET, &format!("/search?{asked}"), None)
        .await
}

fn measures(clicks: i32, impressions: i32, position: f64) -> Value {
    let ctr = f64::from(clicks) / f64::from(impressions);
    json!({ "clicks": clicks, "impressions": impressions, "ctr": ctr, "position": position })
}

fn keys(answer: &Value) -> Vec<&str> {
    let rows = answer["rows"].as_array().expect("rows");
    rows.iter().filter_map(|row| row["key"].as_str()).collect()
}

#[tokio::test]
async fn totals_come_from_the_totals_and_name_the_hidden_queries_and_the_days() {
    let server = filled().await;
    let (status, answer) = search(&server, &format!("{WEEK}&compare=previous")).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let totals = &answer["totals"];
    assert_eq!(totals["clicks"], 44);
    assert_eq!(totals["impressions"], 700);
    assert_eq!(totals["position"], 5.5, "(1,900 + 50 + 1,900) / 700");
    assert_eq!(totals["before"], measures(4, 80, 3.0));
    assert_eq!(totals["change"]["clicks"], 40.0);
    assert_eq!(totals["change"]["clicksShare"], 10.0);
    assert_eq!(
        (answer["compareFrom"].as_str(), answer["compareTo"].as_str()),
        (Some("2026-02-16"), Some("2026-02-22"))
    );
    let hidden = &answer["hiddenQueries"];
    assert_eq!(
        (&hidden["clicks"], &hidden["impressions"]),
        (&json!(4), &json!(50))
    );
    assert_eq!(hidden["clicksShare"], 4.0 / 44.0);
    let days = json!({ "days": 7, "notRead": 1, "cut": 1, "fresh": 1 });
    assert_eq!(answer["days"], days);
    assert_eq!(answer["sources"], json!([SOURCE]));
}

#[tokio::test]
async fn rows_by_query_are_weighted_sorted_and_compared() {
    let server = filled().await;
    let (_, answer) = search(&server, &format!("{WEEK}&compare=previous&group=query")).await;
    assert_eq!(
        keys(&answer),
        ["exampleshop login", "example shoes", "red boots"],
        "ties by name"
    );
    assert_eq!(answer["totalRows"], 3);
    let boots = &answer["rows"][2];
    assert_eq!(boots["position"], 6.8, "(1,600 + 1,800) / 500");
    let shoes = &answer["rows"][1];
    assert_eq!(shoes["before"], measures(4, 80, 3.0));
    assert_eq!(shoes["change"]["position"], -1.0, "better");

    let (_, by_change) = search(
        &server,
        &format!("{WEEK}&compare=previous&sort=clicks_change"),
    )
    .await;
    assert_eq!(
        keys(&by_change),
        ["exampleshop login", "red boots", "example shoes"]
    );
    let (_, by_position) = search(&server, &format!("{WEEK}&sort=position")).await;
    assert_eq!(
        keys(&by_position),
        ["exampleshop login", "example shoes", "red boots"],
        "best first"
    );
    let (_, paged) = search(&server, &format!("{WEEK}&limit=25&offset=2")).await;
    assert_eq!(
        (keys(&paged), &paged["totalRows"]),
        (vec!["red boots"], &json!(3))
    );
}

#[tokio::test]
async fn filters_read_the_rows_and_the_brand_split_uses_the_project_name() {
    let server = filled().await;
    let (_, answer) = search(&server, WEEK).await;
    let split = &answer["brandSplit"];
    assert_eq!(split["terms"], json!(["example"]));
    assert_eq!(
        split["brand"],
        measures(30, 150, 1.7),
        "with and without the space"
    );
    assert_eq!(split["notBrand"], measures(10, 500, 6.8));

    let (_, brand) = search(&server, &format!("{WEEK}&brand=not_brand")).await;
    assert_eq!(
        (&brand["totals"]["clicks"], &brand["hiddenQueries"]),
        (&json!(10), &Value::Null)
    );
    assert_eq!(brand["brandSplit"], Value::Null);
    let (_, boots) = search(&server, &format!("{WEEK}&query=BOOTS")).await;
    assert_eq!(keys(&boots), ["red boots"]);
    let (_, not_boots) = search(
        &server,
        &format!("{WEEK}&query=boots&queryMatch=not_contains"),
    )
    .await;
    assert_eq!(not_boots["totals"]["clicks"], 30);
    let (_, shoes) = search(
        &server,
        &format!("{WEEK}&page=https://example.com/s&pageMatch=starts_with&group=page"),
    )
    .await;
    assert_eq!(keys(&shoes), ["https://example.com/shoes"]);
    let (_, mobile) = search(&server, &format!("{WEEK}&device=mobile&country=usa")).await;
    assert_eq!(mobile["totals"]["clicks"], 6, "from the totals");
    let (_, bing) = search(&server, &format!("{WEEK}&engine=bing")).await;
    assert_eq!(
        (&bing["totals"]["clicks"], &bing["sources"]),
        (&json!(0), &json!([]))
    );
}

#[tokio::test]
async fn points_by_day_and_week_mark_their_days_and_the_default_range_is_settled() {
    let server = filled().await;
    let (_, days) = search(&server, &format!("{WEEK}&points=day&compare=year")).await;
    let points = days["points"].as_array().expect("points");
    assert_eq!(points.len(), 7);
    assert_eq!(
        (&points[0]["key"], &points[0]["clicks"]),
        (&json!("2026-02-23"), &json!(18))
    );
    assert_eq!(
        (&points[2]["key"], &points[2]["notRead"]),
        (&json!("2026-02-25"), &json!(1))
    );
    assert_eq!(points[0]["before"]["clicks"], 0, "nothing a year before");
    assert_eq!(days["compareFrom"], "2025-02-24");
    let (_, weeks) = search(&server, &format!("{WEEK}&points=week")).await;
    let week = &weeks["points"][0];
    assert_eq!(
        (&week["key"], &week["clicks"]),
        (&json!("2026-02-23"), &json!(44))
    );
    assert_eq!(
        (&week["notRead"], &week["cut"], &week["fresh"]),
        (&json!(1), &json!(1), &json!(1))
    );

    let (_, usual) = search(&server, "").await;
    assert_eq!(
        (usual["from"].as_str(), usual["to"].as_str()),
        (Some("2026-02-02"), Some("2026-03-01"))
    );
}

#[tokio::test]
async fn the_answer_comes_as_csv_and_wrong_asks_are_refused() {
    let server = filled().await;
    let path = server.path(&format!("/search?{WEEK}&format=csv"));
    let request = axum::http::Request::get(path)
        .body(axum::body::Body::empty())
        .expect("a request");
    let answer = server
        .host
        .send(&crate::SiteDataModule, Some(&server.owner), request)
        .await;
    let kind = answer.headers()[axum::http::header::CONTENT_TYPE]
        .to_str()
        .ok()
        .map(str::to_owned);
    assert_eq!(kind.as_deref(), Some("text/csv; charset=utf-8"));
    let body = axum::body::to_bytes(answer.into_body(), 100_000)
        .await
        .expect("a body");
    let lines: Vec<&str> = std::str::from_utf8(&body).expect("text").lines().collect();
    assert_eq!(lines[0], "key,clicks,impressions,ctr,position");
    assert_eq!(lines[1], "\"exampleshop login\",20,50,0.4,1");

    let refusals = [
        ("limit=10", "A page holds 25 to 1,000 rows."),
        (
            "from=2026-02-23",
            "Give both days of the range, or neither.",
        ),
        (
            "from=2026-03-01&to=2026-02-23",
            "The first day must not come after the last.",
        ),
        (
            "from=23.02.2026&to=2026-03-01",
            "Give the day as YYYY-MM-DD.",
        ),
        (
            "group=week",
            "Group by date, query, page, country, device or search_type.",
        ),
        ("brand=maybe", "Choose all, brand or not_brand."),
    ];
    for (asked, sentence) in refusals {
        let (status, refused) = search(&server, asked).await;
        assert_eq!(
            (status, &refused["message"]),
            (StatusCode::UNPROCESSABLE_ENTITY, &json!(sentence)),
            "{asked}"
        );
    }
}

#[tokio::test]
async fn brand_terms_are_saved_folded_and_go_back_to_the_project_when_emptied() {
    let server = sample_server().await;
    let (status, usual) = server.send(Method::GET, "/brand-terms", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        usual,
        json!({ "terms": ["example"], "madeFromProject": true })
    );
    let written = json!({ "terms": ["  Example   Shop ", "exampleshop", "Ácme"] });
    let (_, saved) = server
        .send(Method::PUT, "/brand-terms", Some(written))
        .await;
    assert_eq!(
        saved,
        json!({ "terms": ["example shop", "ácme"], "madeFromProject": false })
    );
    let (_, read) = server.send(Method::GET, "/brand-terms", None).await;
    assert_eq!(read, saved);
    let (status, refused) = server
        .send(Method::PUT, "/brand-terms", Some(json!({ "terms": ["x"] })))
        .await;
    let sentence = "A brand term has 2 to 60 characters; \"x\" does not.";
    assert_eq!(
        (status, &refused["message"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!(sentence))
    );
    let (_, emptied) = server
        .send(Method::PUT, "/brand-terms", Some(json!({ "terms": [] })))
        .await;
    assert_eq!(emptied, usual);
}

#[tokio::test]
async fn movers_are_split_into_sides_with_a_likely_reason() {
    let server = filled().await;
    let (status, moved) = server
        .send(Method::GET, &format!("/search/movers?{WEEK}"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(
        (&moved["compareFrom"], &moved["compareTo"]),
        (&json!("2026-02-16"), &json!("2026-02-22"))
    );
    let shoes = &moved["winners"][0];
    assert_eq!(
        (&shoes["key"], &shoes["clicksChange"]),
        (&json!("example shoes"), &json!(6))
    );
    assert_eq!(
        shoes["reason"], "position",
        "from 3.0 to 2.0, on the same page"
    );
    assert_eq!(shoes["topPage"], "https://example.com/shoes");
    let new: Vec<&Value> = moved["new"]
        .as_array()
        .expect("new")
        .iter()
        .map(|row| &row["key"])
        .collect();
    assert_eq!(
        new,
        [&json!("exampleshop login"), &json!("red boots")],
        "the most clicks first"
    );
    assert_eq!(moved["new"][0]["reason"], "new");
    assert_eq!((&moved["losers"], &moved["lost"]), (&json!([]), &json!([])));

    let (_, pages) = server
        .send(
            Method::GET,
            &format!("/search/movers?{WEEK}&group=page&brand=brand"),
            None,
        )
        .await;
    let winners: Vec<&Value> = pages["winners"]
        .as_array()
        .expect("winners")
        .iter()
        .map(|row| &row["key"])
        .collect();
    assert_eq!(winners, [&json!("https://example.com/shoes")]);
    assert_eq!(
        pages["new"][0]["key"], "https://example.com/login",
        "boots is not a brand query"
    );
    assert_eq!(pages["new"].as_array().map(Vec::len), Some(1));
}
