// SPDX-License-Identifier: Apache-2.0
//! What a wrong form costs: nothing. A supplier of this build refuses it before there is a run, so no unit of the month
//! is used and no other server hears of it.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_api::compose;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};
use time::Duration;

use crate::research::Project;
use crate::server::Server;

/// The accounts of the operator, so every supplier could be asked.
const ACCOUNTS: [(&str, &str); 11] = [
    ("BRAVE_API_KEY", "made-up-key"),
    ("EXA_API_KEY", "made-up-key"),
    ("PRISM_FORUMS_API_KEY", "made-up-key"),
    ("PRISM_FORUMS_API_ORIGIN", "https://forums.supplier.example"),
    ("PRISM_PLACES_API_KEY", "made-up-key"),
    ("PRISM_PLACES_API_ORIGIN", "https://places.supplier.example"),
    ("SEARCHAPI_API_KEY", "made-up-key"),
    ("SERPAPI_KEY", "made-up-key"),
    ("XAI_API_KEY", "made-up-key"),
    ("XAI_MODEL", "made-up-model"),
    ("YOU_API_KEY", "made-up-key"),
];

/// The connection to the supplier of the grid breaks after a search was sent.
const LOST: &str = r#"{ "exchanges": [{
    "name": "a lost answer",
    "request": { "url": "https://www.searchapi.io/api/v1/search" },
    "answer": { "reason": "connection_closed" }
}] }"#;

/// A wrong form for every operation of each supplier.
fn wrong_forms() -> Vec<(&'static str, &'static str, Value)> {
    let long = json!({ "prompt": "a".repeat(4_001) });
    let abroad = json!({ "keyword": "salon", "country": "Spain" });
    vec![
        ("brave-answers", "answers", long.clone()),
        ("exa-answer", "answers", long.clone()),
        ("grok-search", "answers", long.clone()),
        ("you-research", "answers", long),
        (
            "prism-forums",
            "discussions",
            json!({ "query": "salon", "limit": 0 }),
        ),
        (
            "prism-places",
            "places",
            json!({ "query": "salon", "near": "Lyon", "limit": 21 }),
        ),
        (
            "searchapi",
            "answers",
            json!({ "prompt": "Which salon?", "engine": "other" }),
        ),
        ("searchapi", "keywords", abroad.clone()),
        ("searchapi", "local-grid", grid(99)),
        ("searchapi", "rank", json!({ "keyword": "a".repeat(701) })),
        ("serpapi", "answers", json!({ "prompt": " " })),
        ("serpapi", "keywords", abroad),
        (
            "serpapi",
            "news",
            json!({ "query": "salon", "order": "oldest" }),
        ),
        ("serpapi", "rank", json!({ "device": "mobile" })),
        (
            "serpapi",
            "transcript",
            json!({ "video": "https://www.example.com/watch" }),
        ),
        ("serpapi", "videos", json!({ "query": "a".repeat(201) })),
    ]
}

/// Nine points on a map, which are nine calls.
fn grid(spacing: u32) -> Value {
    json!({
        "keyword": "salon", "placeId": "ChIJmade-up_place", "latitude": 45.76, "longitude": 4.83, "gridSize": "3x3",
        "spacingMeters": spacing,
    })
}

fn run_of(supplier: &str, operation: &str, input: &Value) -> Value {
    json!({ "providerId": supplier, "capability": operation, "input": input })
}

#[tokio::test]
async fn a_wrong_form_uses_no_unit() {
    let others = Arc::new(Recorded::from_files(&[LOST]));
    let server = Server::reaching(others.clone(), &compose(), &ACCOUNTS).await;
    let owner = operator_of(&two_workspaces()[0]);
    let project = Project::of(&server, owner.clone()).await;
    let read = async |path: &str| {
        let (status, answer) = server.ask(&owner, (Method::GET, path), None).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer
    };

    let listed = read("/v1/providers").await;
    let forms = wrong_forms();
    for supplier in listed.as_array().expect("a list") {
        let id = supplier["id"].as_str().expect("an id");
        if !forms.iter().any(|(of, _, _)| *of == id) {
            continue;
        }
        assert_eq!(supplier["configured"], true, "{id}");
        for offer in supplier["capabilities"].as_array().expect("a list") {
            let has_a_form = forms.iter().any(|(of, name, _)| *of == id && offer == name);
            assert!(has_a_form, "no wrong form of {id} {offer} is tried");
        }
    }
    for (supplier, operation, input) in &forms {
        let run = run_of(supplier, operation, input);
        let (status, refusal) = project.post("runs", run).await;
        assert_eq!(
            status,
            StatusCode::BAD_REQUEST,
            "{supplier} {operation}: {refusal}"
        );
    }
    assert_eq!(project.whole_runs().await, Vec::<Value>::new());
    server.work_after(Duration::ZERO).await;
    let used = |usage: &Value| (usage["meteredRuns"].clone(), usage["reservedUnits"].clone());
    assert_eq!(used(&read("/v1/usage").await), (json!(0), json!(0)));
    assert_eq!(others.asked().len(), 0, "no supplier heard of a wrong form");

    let (status, run) = project
        .post("runs", run_of("searchapi", "local-grid", &grid(100)))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{run}");
    server.work_after(Duration::ZERO).await;
    assert_eq!(used(&read("/v1/usage").await), (json!(1), json!(9)));
    assert_eq!(others.asked().len(), 1, "a grid ends at a lost answer");
}
