// SPDX-License-Identifier: Apache-2.0
//! Visits by Pinler's channels, measures a source does not give, two currencies, and the visits from answer engines
//! with the host list applied when they are read.

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::SystemIds;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_site_source_api::fake::{FakeSource, SAMPLE};
use ever_pinler_site_source_api::{Day, Money, VisitRow};
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use serde_json::{Value, json};
use time::Date;
use time::macros::date;

use super::open;
use super::tests::{COVERING, SOURCE, Server, server_offering};
use super::visits::{AnswerEngineVisitsView, engine_visits};
use crate::SiteDataModule;
use crate::domain::engines::AnswerEngines;
use crate::domain::figures::Compare;
use crate::store::connections::connections_of;
use crate::store::{Written, replace_visit_day};

const RANGE: &str = "from=2026-02-01&to=2026-02-28";

fn visit(page: &str, channel: Option<&str>, source: Option<&str>, sessions: u64) -> VisitRow {
    VisitRow {
        page: page.to_owned(),
        channel: channel.map(str::to_owned),
        source: source.map(str::to_owned),
        sessions: Some(sessions),
        users: Some(sessions),
        key_events: None,
        revenue: None,
    }
}

fn paid(row: VisitRow, micros: i64, currency: &str) -> VisitRow {
    VisitRow {
        revenue: Some(Money {
            micros,
            currency: currency.to_owned(),
        }),
        ..row
    }
}

/// A server whose source is connected, with these visit rows stored as the import stores them.
async fn stored(fake: FakeSource, days: Vec<(Date, Vec<VisitRow>)>) -> Server {
    let server = server_offering(fake, None, |host| host).await;
    let (status, made) = server.connect(SOURCE, COVERING).await;
    assert_eq!(status, StatusCode::OK, "{made}");
    let workspace = two_workspaces()[0].id;
    let app = server.database.app().await;
    let txn = app
        .tenant_txn(&TenantScope::for_workspace(workspace))
        .await
        .expect("a transaction");
    let connection = connections_of(&txn, server.project)
        .await
        .expect("read")
        .remove(0);
    for (day, rows) in days {
        let written = Written {
            day: Day(day),
            settled: true,
            cut: false,
        };
        replace_visit_day(&txn, &SystemIds, &connection, written, rows, TEST_NOW)
            .await
            .expect("a day");
    }
    txn.commit().await.expect("kept");
    server
}

fn sample() -> FakeSource {
    FakeSource::sample().expect("the sample")
}

fn keys_and_sessions(rows: &Value) -> Vec<(String, i64)> {
    let rows = rows.as_array().expect("rows");
    let pair = |row: &Value| {
        (
            row["key"].as_str().unwrap_or_default().to_owned(),
            row["sessions"].as_i64().unwrap_or(-1),
        )
    };
    rows.iter().map(pair).collect()
}

#[tokio::test]
async fn the_words_of_each_source_land_in_pinlers_channels_and_a_measure_nobody_gives_is_null() {
    let rows = vec![
        visit("/shoes", Some("Organic Search"), Some("google.com"), 10),
        visit("/shoes", Some("cpc"), Some("google.com"), 4),
        visit(
            "/guide",
            Some("Organic Social"),
            Some("social.example.net"),
            3,
        ),
        visit("/guide", Some("Email"), None, 2),
        visit("/", Some("Referral"), Some("chatgpt.com"), 5),
        visit("/", Some("(none)"), Some("(direct)"), 7),
        visit("/", Some("Display"), Some("ads.example.net"), 1),
        visit("/", None, Some("news.example.org"), 6),
    ];
    let server = stored(sample(), vec![(date!(2026 - 02 - 10), rows)]).await;
    let (status, answer) = server
        .send(Method::GET, &format!("/visits?{RANGE}&group=channel"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let expected = [
        ("organic_search", 10),
        ("direct", 7),
        ("referral", 6),
        ("answer_engine", 5),
        ("paid_search", 4),
        ("social", 3),
        ("email", 2),
        ("other", 1),
    ];
    let expected: Vec<(String, i64)> = expected
        .iter()
        .map(|(key, count)| ((*key).to_owned(), *count))
        .collect();
    assert_eq!(keys_and_sessions(&answer["rows"]), expected);
    assert_eq!(answer["given"], json!(["sessions", "users"]));
    let totals = &answer["totals"];
    assert_eq!(
        (
            &totals["sessions"],
            &totals["keyEvents"],
            &totals["revenue"]
        ),
        (&json!(38), &Value::Null, &Value::Null)
    );

    let (_, only) = server
        .send(
            Method::GET,
            &format!("/visits?{RANGE}&group=page&channel=answer_engine"),
            None,
        )
        .await;
    assert_eq!(keys_and_sessions(&only["rows"]), [("/".to_owned(), 5)]);
    let (_, sources) = server
        .send(
            Method::GET,
            &format!("/visits?{RANGE}&group=source&source=example"),
            None,
        )
        .await;
    let names: Vec<String> = keys_and_sessions(&sources["rows"])
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    assert_eq!(
        names,
        ["news.example.org", "social.example.net", "ads.example.net"]
    );
}

#[tokio::test]
async fn the_days_before_are_compared_and_revenue_keeps_each_currency() {
    let after = vec![
        paid(
            visit("/shoes", Some("Organic Search"), Some("google.com"), 30),
            5_000_000,
            "EUR",
        ),
        paid(
            visit("/shoes", Some("Referral"), Some("shop.example.net"), 10),
            2_000_000,
            "USD",
        ),
    ];
    let before = vec![paid(
        visit("/shoes", Some("Organic Search"), Some("google.com"), 20),
        1_000_000,
        "EUR",
    )];
    let days = vec![
        (date!(2026 - 02 - 10), after),
        (date!(2026 - 01 - 13), before),
    ];
    let server = stored(sample(), days).await;
    let asked = format!("/visits?{RANGE}&compare=previous&points=week");
    let (status, answer) = server.send(Method::GET, &asked, None).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let totals = &answer["totals"];
    let money = json!([{ "micros": 5_000_000, "currency": "EUR" }, { "micros": 2_000_000, "currency": "USD" }]);
    assert_eq!(
        (&totals["sessions"], &totals["revenue"]),
        (&json!(40), &money)
    );
    assert_eq!(totals["before"]["sessions"], 20);
    assert_eq!(
        (
            &totals["change"]["sessions"],
            &totals["change"]["sessionsShare"]
        ),
        (&json!(20.0), &json!(1.0))
    );
    assert_eq!(answer["compareFrom"], "2026-01-04");
    let weeks: Vec<&str> = answer["points"]
        .as_array()
        .expect("points")
        .iter()
        .filter_map(|point| point["key"].as_str())
        .collect();
    assert_eq!(
        weeks,
        [
            "2026-01-26",
            "2026-02-02",
            "2026-02-09",
            "2026-02-16",
            "2026-02-23"
        ]
    );
    let third = &answer["points"][2];
    assert_eq!(
        (&third["sessions"], &third["before"]["sessions"]),
        (&json!(40), &json!(20)),
        "the same place of both ranges"
    );

    for wrong in [
        "group=lost",
        "channel=lost",
        "sort=revenue",
        "limit=5",
        "pageMatch=near&page=x",
    ] {
        let (status, _) = server
            .send(Method::GET, &format!("/visits?{wrong}"), None)
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{wrong}");
    }
}

fn engines_of(view: &AnswerEngineVisitsView) -> Vec<(String, Option<i64>)> {
    view.engines
        .iter()
        .map(|row| (row.key.clone(), row.measures.sessions))
        .collect()
}

#[tokio::test]
async fn answer_engine_visits_follow_the_list_as_it_is_when_they_are_read() {
    let rows = vec![
        visit("/shoes", Some("Referral"), Some("chatgpt.com"), 14),
        visit("/guide", Some("Referral"), Some("www.perplexity.ai"), 9),
        visit("/guide", Some("Referral"), Some("answers.example.net"), 4),
        visit("/shoes", Some("Organic Search"), Some("google.com"), 120),
    ];
    let days = vec![
        (date!(2026 - 02 - 10), rows),
        (
            date!(2026 - 01 - 20),
            vec![visit("/shoes", Some("Referral"), Some("chatgpt.com"), 7)],
        ),
    ];
    let server = stored(sample(), days).await;
    let (status, answer) = server
        .send(
            Method::GET,
            &format!("/visits/answer-engines?{RANGE}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(
        (&answer["canTell"], &answer["message"]),
        (&json!(true), &Value::Null)
    );
    assert_eq!(answer["totals"]["sessions"], 23);
    let first = &answer["engines"][0];
    assert_eq!(
        (
            &first["key"],
            &first["sessions"],
            &first["change"]["sessions"]
        ),
        (&json!("openai"), &json!(14), &json!(7.0))
    );
    let page = &answer["pages"][1];
    assert_eq!(
        (&page["engine"], &page["key"]),
        (&json!("perplexity"), &json!("/guide"))
    );
    assert_eq!(
        answer["days"],
        json!([
            { "day": "2026-02-10", "engine": "openai", "sessions": 14, "users": 14, "keyEvents": null, "revenue": null },
            { "day": "2026-02-10", "engine": "perplexity", "sessions": 9, "users": 9, "keyEvents": null, "revenue": null }
        ])
    );

    let cx = server.host.context(&SiteDataModule);
    let opened = open(&cx, &server.owner, server.project)
        .await
        .expect("the project");
    let range = Some(crate::domain::days::Days {
        first: Day(date!(2026 - 02 - 01)),
        last: Day(date!(2026 - 02 - 28)),
    });
    let asked = (range, Some(Compare::Previous));
    let listed = AnswerEngines::of([("answers.example.net", "example")]);
    let other = engine_visits(&cx, &opened, &listed, asked, (100, 0))
        .await
        .expect("an answer");
    assert_eq!(
        engines_of(&other),
        [("example".to_owned(), Some(4))],
        "the same rows, another list, no import"
    );
    let built_in = engine_visits(&cx, &opened, &AnswerEngines::built_in(), asked, (100, 0))
        .await
        .expect("an answer");
    assert_eq!(
        engines_of(&built_in),
        [
            ("openai".to_owned(), Some(14)),
            ("perplexity".to_owned(), Some(9))
        ]
    );
}

#[tokio::test]
async fn a_source_that_names_no_site_says_it_cannot_tell_these_visits_apart() {
    let text = SAMPLE.replace("\"source_hosts\": true", "\"source_hosts\": false");
    let fake = FakeSource::from_file(&text).expect("a fake");
    let server = stored(
        fake,
        vec![(
            date!(2026 - 02 - 10),
            vec![visit("/", Some("Referral"), None, 3)],
        )],
    )
    .await;
    let (status, answer) = server
        .send(
            Method::GET,
            &format!("/visits/answer-engines?{RANGE}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let sentence = "The connected visits sources do not say which site a visit came from, so visits from answer engines cannot be told apart.";
    assert_eq!(
        (&answer["canTell"], &answer["message"]),
        (&json!(false), &json!(sentence))
    );
    assert_eq!(answer["engines"], json!([]));
}
