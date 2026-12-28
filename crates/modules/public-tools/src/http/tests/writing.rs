// SPDX-License-Identifier: Apache-2.0
//! Titles and descriptions, with a made-up model in the place of the operator's.

use std::pin::pin;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::http::StatusCode;
use ever_pinler_core::clock::Clock as _;
use ever_pinler_db::Db;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_plugin_api::outbound::{HttpRequest, HttpStream, Outbound, OutboundError};
use sea_orm::EntityTrait as _;
use serde_json::{Value, json};
use time::Duration;

use super::{HERE, Server, THERE, header_of};
use crate::daily::tests::somebody_waits_for_a_row;
use crate::daily::{self, Spent, day};
use crate::model::tests::MadeUpModel;
use crate::settings::tests::env;

const SET_UP: [(&str, &str); 3] = [
    (
        "PINLER_PUBLIC_TOOLS_MODEL_URL",
        "https://models.example/v1/",
    ),
    ("PINLER_PUBLIC_TOOLS_MODEL", "writer"),
    ("PINLER_PUBLIC_TOOLS_MODEL_KEY", "made-up-key"),
];
const DAY_IS_FULL: &str =
    "This tool reached its daily limit on this installation. Try again tomorrow.";

async fn server(more: &[(&str, &str)], model: &Arc<MadeUpModel>) -> Server {
    let values: Vec<_> = SET_UP.iter().chain(more).copied().collect();
    let server = Server::with(&values).await;
    server.reaching(Arc::<MadeUpModel>::clone(model))
}

fn keyword() -> Value {
    json!({ "keyword": "time tracking" })
}

#[tokio::test]
async fn the_model_is_asked_and_read_as_before() {
    let file = include_str!("../../../../../../tests/golden/public-tools/writing.json");
    let file: Value = serde_json::from_str(file).expect("cases");
    let cases = file["cases"].as_array().expect("cases");
    let model = Arc::new(MadeUpModel::default());
    let server = server(&[], &model).await;
    for (place, case) in cases.iter().enumerate() {
        let name = &case["name"];
        let answer = &case["input"][2];
        let status = answer["status"]
            .as_u64()
            .and_then(|status| u16::try_from(status).ok());
        let body = answer["body"].as_str().expect("a body");
        model.answers_now(status.expect("a status"), body);
        let path = match case["input"][0].as_str() {
            Some("titleIdeas") => "/title-ideas",
            _ => "/meta-descriptions",
        };
        let network = format!("198.51.100.{place}");
        let sent = Some(case["input"][1].clone());
        let answer = server.ask((&network, None), path, sent).await;
        if case["error"].is_null() {
            assert_eq!(answer.status, StatusCode::OK, "{name}: {}", answer.body);
            assert_eq!(answer.body, case["output"], "{name}");
        } else {
            assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY, "{name}");
            assert_eq!(answer.body["message"], case["error"], "{name}");
        }
        let asked = model.asked();
        assert_eq!(asked.len(), 1, "{name}");
        let body: Value = serde_json::from_slice(&asked[0].body.0).expect("a body");
        assert_eq!(body, case["request"]["body"], "{name}");
    }
}

#[tokio::test]
async fn an_installation_without_a_model_says_so_and_counts_nothing() {
    let without = Server::with(&[]).await;
    for (path, body) in [
        ("/title-ideas", json!({ "keyword": "time tracking" })),
        ("/meta-descriptions", json!({ "title": "Guide" })),
    ] {
        for _ in 0..12 {
            let answer = without.post(path, body.clone()).await;
            assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
            let sentence = "Writing suggestions are not set up on this installation.";
            assert_eq!(answer.body["message"], sentence);
        }
    }
    let model = Arc::new(MadeUpModel::says("One"));
    let with = server(&[], &model).await;
    for (server, expected) in [(&without, false), (&with, true)] {
        let catalogue = server.get("").await;
        let tools = catalogue.body["tools"].as_array().expect("tools");
        for id in ["title-ideas", "meta-descriptions"] {
            let tool = tools.iter().find(|tool| tool["id"] == id).expect(id);
            assert_eq!(tool["available"], expected);
        }
    }
}

#[tokio::test]
async fn what_the_model_is_asked_for_has_its_sizes() {
    let model = Arc::new(MadeUpModel::says("One"));
    let server = server(&[], &model).await;
    let long = |count: usize| "é".repeat(count);
    let mut network = 0;
    let mut status = async |path: &str, body: Value| {
        network += 1;
        let network = format!("192.0.2.{network}");
        server.ask((&network, None), path, Some(body)).await.status
    };
    for (path, fitting) in [
        (
            "/title-ideas",
            json!({ "keyword": format!(" {} ", long(80)), "audience": long(80) }),
        ),
        (
            "/title-ideas",
            json!({ "keyword": "a", "tone": "comparison", "audience": " " }),
        ),
        (
            "/meta-descriptions",
            json!({ "title": long(120), "keywords": long(160), "summary": long(1000) }),
        ),
        (
            "/meta-descriptions",
            json!({ "title": "a", "keywords": "", "summary": "" }),
        ),
    ] {
        assert_eq!(status(path, fitting).await, StatusCode::OK);
    }
    for (path, wrong) in [
        ("/title-ideas", json!({})),
        ("/title-ideas", json!({ "keyword": "  " })),
        ("/title-ideas", json!({ "keyword": long(81) })),
        (
            "/title-ideas",
            json!({ "keyword": "a", "tone": "clickbait" }),
        ),
        (
            "/title-ideas",
            json!({ "keyword": "a", "audience": long(81) }),
        ),
        ("/title-ideas", json!({ "keyword": "a", "more": 1 })),
        ("/meta-descriptions", json!({ "title": "" })),
        ("/meta-descriptions", json!({ "title": long(121) })),
        (
            "/meta-descriptions",
            json!({ "title": "a", "keywords": long(161) }),
        ),
        (
            "/meta-descriptions",
            json!({ "title": "a", "summary": long(1001) }),
        ),
    ] {
        assert_eq!(status(path, wrong).await, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn a_caller_writes_ten_times_an_hour_with_both_tools() {
    let model = Arc::new(MadeUpModel::says("One"));
    let server = server(&[], &model).await;
    for call in 0..10 {
        let (path, body) = if call % 2 == 0 {
            ("/title-ideas", json!({ "keyword": "a" }))
        } else {
            ("/meta-descriptions", json!({ "title": "a" }))
        };
        assert_eq!(server.post(path, body).await.status, StatusCode::OK);
    }
    let refused = server
        .ask((HERE, None), "/title-ideas", Some(keyword()))
        .await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    let sentence = "You have run 10 of these checks in an hour.";
    assert_eq!(refused.body["message"], sentence);
    let another = server
        .ask((THERE, None), "/title-ideas", Some(keyword()))
        .await;
    assert_eq!(another.status, StatusCode::OK);
}

#[tokio::test]
async fn the_day_has_one_total_and_a_refused_call_counts_nowhere() {
    let model = Arc::new(MadeUpModel::says("One"));
    let limit = [("PINLER_PUBLIC_TOOLS_MODEL_DAILY_LIMIT", "3")];
    let server = server(&limit, &model).await;
    let ask = async |network: &str| {
        server
            .ask((network, None), "/title-ideas", Some(keyword()))
            .await
    };
    model.answers_now(500, "");
    let failed = ask(HERE).await;
    assert_eq!(failed.status, StatusCode::UNPROCESSABLE_ENTITY, "it counts");
    model.answers_now(200, r#"{"choices":[{"message":{"content":"One"}}]}"#);
    for _ in 0..2 {
        assert_eq!(ask(THERE).await.status, StatusCode::OK);
    }
    model.asked();
    let begun = server.host.clock().now();
    for _ in 0..12 {
        let refused = ask(HERE).await;
        assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            refused.body["message"], DAY_IS_FULL,
            "never the limit of the caller"
        );
        assert_eq!(refused.body["statusCode"], 429);
        let seconds: i64 = header_of(&refused, "retry-after").parse().expect("seconds");
        let end = begun + Duration::seconds(seconds);
        assert_eq!(end.to_hms(), (0, 0, 0), "the day ends at midnight in UTC");
    }
    assert_eq!(model.asked().len(), 0, "nothing is spent");
    server.host.clock().advance(Duration::DAY);
    assert_eq!(ask(HERE).await.status, StatusCode::OK);
}

/// Two servers of one installation, each with counts of its own in memory.
#[tokio::test]
async fn two_servers_reach_the_total_of_the_day_together() {
    let model = Arc::new(MadeUpModel::says("One"));
    let limit = [("PINLER_PUBLIC_TOOLS_MODEL_DAILY_LIMIT", "5")];
    let first = server(&limit, &model).await;
    let second = first.another(&[&SET_UP[..], &limit[..]].concat()).await;
    let second = second.reaching(Arc::<MadeUpModel>::clone(&model));
    let (mut written, mut refused) = (0, 0);
    for call in 0..6 {
        let network = format!("192.0.2.{call}");
        let ask = async |server: &Server| {
            let answer = server
                .ask((&network, None), "/title-ideas", Some(keyword()))
                .await;
            answer.status
        };
        let (one, other) = tokio::join!(ask(&first), ask(&second));
        for status in [one, other] {
            match status {
                StatusCode::OK => written += 1,
                StatusCode::TOO_MANY_REQUESTS => refused += 1,
                status => panic!("answered {status}"),
            }
        }
    }
    assert_eq!((written, refused), (5, 7));
    assert_eq!(model.asked().len(), 5);
    let restarted = first.another(&[&SET_UP[..], &limit[..]].concat()).await;
    let answer = restarted
        .ask((HERE, None), "/title-ideas", Some(keyword()))
        .await;
    assert_eq!(
        answer.body["message"], DAY_IS_FULL,
        "a restart gives nothing back"
    );
}

/// The model of the operator, which looks up what is stored of the day at the moment it is asked.
struct LooksFirst {
    model: MadeUpModel,
    db: Db,
    stored: Mutex<Vec<i32>>,
}

#[async_trait]
impl Outbound for LooksFirst {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let txn = self.db.plain_txn().await.expect("a transaction");
        let day = day::Entity::find().one(txn.conn()).await.expect("a day");
        let used = day.map_or(0, |day| day.used);
        self.stored.lock().expect("a list").push(used);
        self.model.open(request).await
    }

    async fn text_records(&self, name: &str) -> Result<Vec<String>, OutboundError> {
        self.model.text_records(name).await
    }
}

#[tokio::test]
async fn a_call_is_stored_before_the_model_is_asked() {
    let without = Server::with(&SET_UP).await;
    let model = Arc::new(LooksFirst {
        model: MadeUpModel::says("One"),
        db: without.database.app().await,
        stored: Mutex::default(),
    });
    let server = without.reaching(Arc::<LooksFirst>::clone(&model));
    for _ in 0..3 {
        let answer = server
            .ask((HERE, None), "/title-ideas", Some(keyword()))
            .await;
        assert_eq!(answer.status, StatusCode::OK);
    }
    assert_eq!(*model.stored.lock().expect("a list"), [1, 2, 3]);
}

/// Another server of the installation has taken the last place of the day and not yet stored it.
#[tokio::test]
async fn a_server_that_waits_for_the_last_place_asks_nothing() {
    let model = Arc::new(MadeUpModel::says("One"));
    let limit = [("PINLER_PUBLIC_TOOLS_MODEL_DAILY_LIMIT", "1")];
    let server = server(&limit, &model).await;
    let now = server.host.clock().now();
    let other = server.database.app().await;
    let last = other.plain_txn().await.expect("a transaction");
    let is_counted = daily::count(&last, Spent::Model, 1, now).await;
    assert!(is_counted.expect("a count"));

    let mut asking = pin!(server.ask((HERE, None), "/title-ideas", Some(keyword())));
    tokio::select! {
        _ = &mut asking => panic!("the server did not wait"),
        () = somebody_waits_for_a_row(&other) => {}
    }
    assert_eq!(model.asked().len(), 0);
    last.commit().await.expect("a stored count");
    let refused = asking.await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refused.body["message"], DAY_IS_FULL);
    assert_eq!(model.asked().len(), 0);
}

#[tokio::test]
async fn a_total_of_nothing_stops_the_writing() {
    for value in ["0", ""] {
        let model = Arc::new(MadeUpModel::says("One"));
        let limit = [("PINLER_PUBLIC_TOOLS_MODEL_DAILY_LIMIT", value)];
        let server = server(&limit, &model).await;
        let refused = server
            .ask((HERE, None), "/title-ideas", Some(keyword()))
            .await;
        assert_eq!(refused.body["message"], DAY_IS_FULL);
        assert_eq!(model.asked().len(), 0);
    }
}

#[tokio::test]
async fn nothing_is_spent_that_cannot_be_counted() {
    let model = Arc::new(MadeUpModel::says("One"));
    let mut server = server(&[], &model).await;
    // A database without the table of the module cannot count.
    let database = TestDatabase::migrated([]).await;
    let host = TestHost::new(database.app().await).env(env(&SET_UP));
    server.host = host.outbound(Arc::<MadeUpModel>::clone(&model));
    for _ in 0..12 {
        let refused = server
            .ask((HERE, None), "/title-ideas", Some(keyword()))
            .await;
        assert_eq!(refused.status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(header_of(&refused, "retry-after"), "30");
        let sentence =
            "Pinler is running as many of these checks as it can right now. Try again in a minute.";
        assert_eq!(refused.body["message"], sentence);
    }
    assert_eq!(model.asked().len(), 0);
}
