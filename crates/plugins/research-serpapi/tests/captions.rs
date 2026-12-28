// SPDX-License-Identifier: Apache-2.0
//! The captions of a video are paid for, so the free lookup of the video comes first.
#![expect(
    clippy::expect_used,
    reason = "the helpers of a test stop it where it fails"
)]

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_core::contract::{CallError, Failure};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_research_serpapi::{HOST, KEY_FIELD, ResearchSerpApi};
use ever_pinler_research_provider_api::testing::conformance::Case;
use ever_pinler_supplier_evidence::testing::provider_with;
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::{Map, Value, json};

const YOUTUBE: &str = "www.youtube.com";

fn shown() -> Value {
    json!({ "json": { "title": "How salons stopped no-shows" } })
}

/// How the reading of a video fails, and the hosts that were asked.
async fn failed(video: Value, captions: Value) -> (CallError, Vec<String>) {
    let exchange = |url: &str, answer: Value| json!({ "name": url, "request": { "url": url }, "answer": answer });
    let exchanges = [
        exchange("https://www.youtube.com/oembed", video),
        exchange("https://serpapi.com/search.json", captions),
    ];
    let sites = Recorded::from_files(&[&json!({ "exchanges": exchanges }).to_string()]);
    let sites = Arc::new(sites);
    let account = BTreeMap::from([(KEY_FIELD.to_owned(), "made-up-key".to_owned())]);
    let outbound = Arc::clone(&sites);
    let provider = provider_with(&ResearchSerpApi, &account, &Map::new(), outbound);
    let [workspace, _] = two_workspaces();
    let input = json!({ "video": "https://youtu.be/dQw4w9WgXcQ" });
    let request = Case::new("captions", "transcript", input).request;
    let provider = provider.expect("a provider");
    let answer = provider.run(&call_in(&workspace), request).await;
    let asked = sites.asked().into_iter();
    let hosts = asked.filter_map(|request| request.url.host_str().map(str::to_owned));
    (answer.expect_err("a failure"), hosts.collect())
}

#[tokio::test]
async fn a_video_that_cannot_be_used_costs_nothing() {
    let withheld = json!({ "status": 403, "text": "" });
    let (error, asked) = failed(withheld, json!({ "json": {} })).await;
    assert_eq!(
        (error.kind, asked),
        (Failure::Permanent, vec![YOUTUBE.to_owned()])
    );
}

/// Nothing is paid for yet, so the run may be made again.
#[tokio::test]
async fn a_site_that_does_not_answer_may_be_asked_again() {
    for lost in [
        json!({ "reason": "timed_out" }),
        json!({ "status": 503, "text": "" }),
    ] {
        let (error, asked) = failed(lost, json!({ "json": {} })).await;
        assert_eq!(
            (error.kind, asked),
            (Failure::Retry, vec![YOUTUBE.to_owned()])
        );
    }
}

#[tokio::test]
async fn a_paid_reading_that_failed_is_not_made_again() {
    let quota = json!({ "json": { "search_metadata": { "status": "Error" } } });
    let (error, asked) = failed(shown(), quota).await;
    assert_eq!(error.kind, Failure::Permanent);
    assert_eq!(
        error.log,
        "The search supplier could not read this video. Check the connection and allowance."
    );
    assert_eq!(asked, [YOUTUBE, HOST]);
}

#[tokio::test]
async fn an_answer_lost_after_the_paid_search_is_not_asked_for_again() {
    let (error, asked) = failed(shown(), json!({ "reason": "connection_closed" })).await;
    assert_eq!(error.kind, Failure::Permanent);
    assert_eq!(asked, [YOUTUBE, HOST]);
}
