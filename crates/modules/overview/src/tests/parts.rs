// SPDX-License-Identifier: Apache-2.0
//! What the two operations answer while each source is on, off, not installed, not set up or failing.

use axum::http::StatusCode;
use ever_pinler_core::principal::Principal;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};

use super::{PROJECT, Server, State, answer_of, get, overview_path};
use crate::OverviewModule;

const STATES: [State; 5] = [
    State::On,
    State::Off,
    State::NotInstalled,
    State::NotSetUp,
    State::Failing,
];

fn caller() -> Principal {
    let [acme, _] = two_workspaces();
    operator_of(&acme)
}

async fn read(server: &Server, path: &str) -> (StatusCode, Value) {
    let caller = caller();
    let answer = server.host.send(&OverviewModule, Some(&caller), get(path));
    answer_of(answer.await).await
}

/// Search figures, or what the answer holds while nobody measures them.
fn search_of(on: bool, clicks: i64, impressions: i64, position: Option<f64>) -> [Value; 3] {
    let kept = |value: Value| if on { value } else { Value::Null };
    [
        kept(json!(clicks)),
        kept(json!(impressions)),
        kept(json!(position)),
    ]
}

fn totals([clicks, impressions, position]: [Value; 3], mentions: Option<u32>) -> Value {
    json!({
        "clicks": clicks,
        "impressions": impressions,
        "averagePosition": position,
        "mentions": mentions,
    })
}

fn day(date: &str, search: [Value; 3], mentions: Option<u32>) -> Value {
    let mut day = totals(search, mentions);
    day["date"] = json!(date);
    day
}

/// The overview of the project while these sources answer.
fn overview(search: bool, answers: bool, ranks: bool) -> Value {
    let named = |count: u32| answers.then_some(count);
    let measured = search || answers;
    let days = [
        day(
            "2026-02-24",
            search_of(search, 10, 100, Some(3.0)),
            named(1),
        ),
        day("2026-02-25", search_of(search, 0, 0, None), named(0)),
    ];
    let before = day("2026-02-20", search_of(search, 4, 50, Some(3.0)), named(1));
    let positions = json!([
        { "date": "2026-02-24", "top3": 1, "top10": 0, "top20": 1, "top50": 0, "top100": 0, "notFound": 1 },
        { "date": "2026-02-26", "top3": 0, "top10": 1, "top20": 0, "top50": 0, "top100": 0, "notFound": 0 },
    ]);
    let shares = json!([
        { "name": "Birch", "host": null, "mentions": 2, "own": false },
        { "name": "Acme", "host": "acme.example.com", "mentions": 1, "own": true },
    ]);
    json!({
        "from": "2026-02-23",
        "to": "2026-03-01",
        "timeZone": "UTC",
        "days": if measured { json!(days) } else { json!([]) },
        "now": totals(search_of(search, 10, 100, Some(3.0)), named(1)),
        "before": totals(search_of(search, 4, 50, Some(3.0)), named(1)),
        "beforeDays": if measured { json!([before]) } else { json!([]) },
        "positions": if ranks { positions } else { json!([]) },
        "answers": if answers { shares } else { Value::Null },
    })
}

/// The page of all projects while these sources answer.
fn portfolio(search: bool, answers: bool, ranks: bool) -> Value {
    let named = |count: u32| answers.then_some(count);
    json!({
        "from": "2026-02-23",
        "to": "2026-03-01",
        "timeZone": "UTC",
        "projects": [{
            "projectId": PROJECT,
            "name": "Acme",
            "domain": "acme.example.com",
            "now": totals(search_of(search, 10, 100, Some(3.0)), named(1)),
            "before": totals(search_of(search, 4, 50, Some(3.0)), named(1)),
            "keywords": ranks.then_some(3),
            "firstPage": ranks.then_some(2),
        }],
    })
}

/// Each source in each state while the other two are on, then all three in the same state. A source that does not answer
/// leaves its own figures empty, never 0, and nothing else changes.
#[tokio::test]
async fn a_source_that_does_not_answer_leaves_only_its_own_figures_empty() {
    let mut table: Vec<[State; 3]> = Vec::new();
    for state in STATES {
        table.push([state, State::On, State::On]);
        table.push([State::On, state, State::On]);
        table.push([State::On, State::On, state]);
        table.push([state; 3]);
    }
    for states in table {
        let [search, answers, ranks] = states;
        let server = Server::with(search, answers, ranks).await;
        let [search, answers, ranks] = states.map(|state| state == State::On);
        let found = read(&server, &overview_path(PROJECT)).await;
        let expected = (StatusCode::OK, overview(search, answers, ranks));
        assert_eq!(found, expected, "the overview with {states:?}");
        let found = read(&server, "/v1/portfolio?days=7").await;
        let expected = (StatusCode::OK, portfolio(search, answers, ranks));
        assert_eq!(found, expected, "all projects with {states:?}");
    }
}

/// Both periods end yesterday, whatever their length. Another length is refused.
#[tokio::test]
async fn a_length_is_7_30_or_90_days_and_30_when_nobody_says() {
    let server = Server::whole().await;
    let path = format!("/v1/projects/{}/overview", PROJECT.0);
    for (query, from) in [
        ("", "2026-01-31"),
        ("?days=7", "2026-02-23"),
        ("?days=30", "2026-01-31"),
        ("?days=90", "2025-12-02"),
    ] {
        for path in [&path, "/v1/portfolio"] {
            let (status, answer) = read(&server, &format!("{path}{query}")).await;
            assert_eq!(status, StatusCode::OK, "{path}{query}");
            let days = [&answer["from"], &answer["to"]];
            assert_eq!(days, [&json!(from), &json!("2026-03-01")], "{path}{query}");
        }
    }
    for query in ["?days=8", "?days=0", "?days=365"] {
        for path in [&path, "/v1/portfolio"] {
            let (status, refused) = read(&server, &format!("{path}{query}")).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{path}{query}");
            let sentence = "days must be one of the following values: 7, 30, 90";
            assert_eq!(refused["message"], sentence, "{path}{query}");
        }
    }
}
