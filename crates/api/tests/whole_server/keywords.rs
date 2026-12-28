// SPDX-License-Identifier: Apache-2.0
//! The free keyword tool with a supplier that is a plugin, and the account of the operator that pays for it.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_api::compose;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};

use crate::server::Server;

/// What the supplier answered when the old server asked it, in the test of the free tools.
const SUPPLIER: &str =
    include_str!("../../../../tests/standin/suppliers/dataforseo/api-public-tools.recorded.json");
const LOGIN: (&str, &str) = ("DATAFORSEO_LOGIN", "operator");
const PASSWORD: (&str, &str) = ("DATAFORSEO_PASSWORD", "made-up");
const A_DAY: (&str, &str) = ("PINLER_PUBLIC_TOOLS_KEYWORD_DAILY_LIMIT", "100");
/// `operator:made-up`.
const OPERATORS_ACCOUNT: &str = "Basic b3BlcmF0b3I6bWFkZS11cA==";

async fn look_up(server: &Server) -> (StatusCode, Value) {
    let [acme, _] = two_workspaces();
    let asked = (Method::POST, "/v1/public-tools/keyword-difficulty");
    let body = json!({ "keywords": ["Time tracking", "time tracking "], "market": "GB" });
    server.ask(&operator_of(&acme), asked, Some(body)).await
}

async fn is_available(server: &Server) -> bool {
    let [acme, _] = two_workspaces();
    let asked = (Method::GET, "/v1/public-tools");
    let (_, catalogue) = server.ask(&operator_of(&acme), asked, None).await;
    let tools = catalogue["tools"].as_array().expect("the tools").iter();
    let mut tool = tools.filter(|tool| tool["id"] == "keyword-difficulty");
    tool.next().expect("the tool")["available"] == true
}

#[tokio::test]
async fn keywords_are_looked_up_with_the_account_of_the_operator() {
    let supplier = Arc::new(Recorded::from_files(&[SUPPLIER]));
    let variables = [LOGIN, PASSWORD, A_DAY];
    let server = Server::reaching(Arc::clone(&supplier) as _, &compose(), &variables).await;
    assert!(is_available(&server).await);
    assert!(supplier.asked().is_empty(), "nobody pays to find out");

    let (status, found) = look_up(&server).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    let row = &found["keywords"][0];
    assert_eq!(
        json!([
            found["market"],
            row["keyword"],
            row["difficulty"],
            row["searchVolume"]
        ]),
        json!(["GB", "time tracking", 71, 9900])
    );
    let [request] = &supplier.asked()[..] else {
        panic!("one call for a lookup");
    };
    let sent = ("authorization".to_owned(), OPERATORS_ACCOUNT.to_owned());
    assert!(request.headers.contains(&sent));
}

#[tokio::test]
async fn without_a_whole_account_or_a_total_of_the_day_the_tool_is_off() {
    for variables in [
        &[A_DAY][..],
        &[LOGIN, A_DAY],
        &[PASSWORD, A_DAY],
        &[LOGIN, PASSWORD],
    ] {
        let server = Server::start(&compose(), variables).await;
        assert!(!is_available(&server).await, "{variables:?}");
        let (status, refused) = look_up(&server).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{variables:?}");
        assert_eq!(
            refused["message"],
            "Keyword data is not set up on this installation."
        );
    }
}
