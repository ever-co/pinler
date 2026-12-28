// SPDX-License-Identifier: Apache-2.0
//! Each fake answers what the old fixture module of the same id answered, value for value. The expected answers are
//! what those modules returned for these inputs.
#![expect(
    clippy::expect_used,
    reason = "the helpers of a test stop it where it fails"
)]

use ever_pinler_core::contract::{Call, Failure};
use ever_pinler_plugin_api::plugin::Plugin;
use ever_pinler_plugin_research_fake::ResearchFake;
use ever_pinler_research_provider_api::old_shape::old_provider;
use ever_pinler_research_provider_api::testing::conformance::sample_project;
use ever_pinler_research_provider_api::{Plan, RunRequest, RunResult};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::{Value, json};

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn request(operation: &str, input: Value) -> RunRequest {
    RunRequest {
        operation: operation.to_owned(),
        input: serde_json::from_value(input).expect("the values of a form"),
        project: sample_project(),
    }
}

async fn ran(id: &str, operation: &str, input: Value) -> Result<Value, (Failure, String)> {
    let provider = ResearchFake::built_in(id)
        .expect("a built-in fake")
        .provider();
    let result = provider.run(&call(), request(operation, input)).await;
    let result: Result<RunResult, _> = result;
    result
        .map(|result| serde_json::to_value(result).expect("JSON"))
        .map_err(|error| (error.kind, error.log))
}

async fn planned(id: &str, operation: &str, input: Value) -> Result<Plan, Option<String>> {
    let provider = ResearchFake::built_in(id)
        .expect("a built-in fake")
        .provider();
    let plan = provider.plan(&call(), request(operation, input)).await;
    plan.map_err(|error| error.person)
}

#[tokio::test]
async fn the_metered_sample_counts_one_call_per_sample_from_one_to_five() {
    let three = json!({ "samples": 3, "term": "salons" });
    assert_eq!(
        planned("metered-sample", "measure", three.clone()).await,
        Ok(Plan::per_call(3))
    );
    let measured = json!({
        "observations": [{ "kind": "local-measurement", "label": "salons", "value": 3 }],
        "recommendations": []
    });
    assert_eq!(ran("metered-sample", "measure", three).await, Ok(measured));
    let five = json!({ "samples": 5.0, "term": "salons" });
    assert_eq!(
        planned("metered-sample", "measure", five).await,
        Ok(Plan::per_call(5))
    );
    for samples in [json!(0), json!(6), json!(2.5), json!("3"), Value::Null] {
        let input = json!({ "samples": samples, "term": "salons" });
        let refused = planned("metered-sample", "measure", input).await;
        assert_eq!(
            refused,
            Err(Some("Enter one to five samples.".to_owned())),
            "{samples}"
        );
    }
}

#[tokio::test]
async fn the_rank_archive_answers_each_recorded_capture_by_its_keyword() {
    let captures = [
        (
            "recorded absence",
            json!({ "value": null, "details": { "state": "not in returned results", "returned": 8 } }),
        ),
        (
            "legacy empty",
            json!({ "value": null, "details": { "state": "not in returned results", "returned": 0 } }),
        ),
        (
            "site listed",
            json!({ "value": null, "details": { "state": "found", "returned": 2 } }),
        ),
        (
            "invalid historical position",
            json!({ "value": -3, "details": { "state": "found", "returned": 2 } }),
        ),
        (
            "empty results",
            json!({ "value": null, "details": { "state": "empty result list", "returned": 0 } }),
        ),
        (
            "partial results",
            json!({ "value": null, "details": { "state": "partial result list", "returned": 2 } }),
        ),
        (
            "numeric rank",
            json!({ "value": 5, "details": { "state": "found", "returned": 6 } }),
        ),
    ];
    for (keyword, sample) in captures {
        let mut rank = json!({ "kind": "rank", "label": keyword });
        let members = sample.as_object().expect("an object").clone();
        rank.as_object_mut().expect("an object").extend(members);
        let expected = json!({
            "observations": [{ "kind": "source", "label": "Source", "value": "Recorded sample" }, rank],
            "recommendations": []
        });
        let input = json!({ "keyword": keyword });
        assert_eq!(
            planned("rank-archive-fixture", "rank", input.clone()).await,
            Ok(Plan::FREE)
        );
        assert_eq!(
            ran("rank-archive-fixture", "rank", input).await,
            Ok(expected),
            "{keyword}"
        );
    }
    for keyword in ["salons", "constructor"] {
        let input = json!({ "keyword": keyword });
        let failed = ran("rank-archive-fixture", "rank", input).await;
        assert_eq!(
            failed,
            Err((Failure::Permanent, "Unknown archived capture".to_owned()))
        );
    }
    let keywords = json!({
        "observations": [
            { "kind": "keyword-suggestion", "label": "installation guide near me", "value": null,
              "details": { "country": "GB", "language": "en" } },
            { "kind": "keyword", "label": "installation guide costs", "value": 0 }
        ],
        "recommendations": []
    });
    assert_eq!(
        ran("rank-archive-fixture", "keywords", json!({})).await,
        Ok(keywords)
    );
}

fn stories(order: &str) -> Value {
    json!({
        "observations": [
            { "kind": "news-search", "label": "salon deposits", "value": 3, "details": { "order": order } },
            { "kind": "news", "label": "Salons add deposits as no-shows climb", "value": order,
              "url": "https://news.example.com/salons-deposits",
              "details": { "publisher": "Example News", "publishedAt": "2026-12-07T08:00:00Z" } },
            { "kind": "news", "label": "Acme Salons opens its hundredth shop", "value": order,
              "url": "https://trade.example.org/acme",
              "details": { "publisher": "Trade Weekly", "publishedAt": "2026-12-06T10:00:00Z" } },
            { "kind": "news", "label": "Barbers try waiting lists for walk-in clients", "value": order,
              "url": "https://city.example.com/waiting-lists",
              "details": { "publisher": null, "publishedAt": null } }
        ],
        "recommendations": []
    })
}

#[tokio::test]
async fn the_news_sample_finds_the_same_three_stories_in_the_order_asked() {
    let plain = json!({ "query": "salon deposits" });
    assert_eq!(
        ran("news-sample", "news", plain).await,
        Ok(stories("most relevant"))
    );
    let unset = json!({ "query": "salon deposits", "order": null });
    assert_eq!(
        ran("news-sample", "news", unset).await,
        Ok(stories("most relevant"))
    );
    let newest = json!({ "query": "salon deposits", "order": "newest first" });
    assert_eq!(
        ran("news-sample", "news", newest).await,
        Ok(stories("newest first"))
    );
}

fn transcript(id: &str) -> Value {
    let said = "Welcome back. Today we talk about no-shows. We ask for ten pounds at booking, and our empty chairs went \
                from one in eight to one in forty.";
    json!({
        "observations": [{
            "kind": "video-transcript",
            "label": "How salons stopped no-shows",
            "value": 27,
            "url": format!("https://www.youtube.com/watch?v={id}"),
            "details": {
                "videoId": id, "channel": "Salon Owners Club", "language": "en", "text": said, "truncated": false
            }
        }],
        "recommendations": []
    })
}

#[tokio::test]
async fn the_video_sample_reads_every_video_address_as_the_same_video() {
    let long = json!({ "video": "https://www.youtube.com/watch?v=abc123&t=30" });
    assert_eq!(
        ran("video-sample", "transcript", long).await,
        Ok(transcript("abc123"))
    );
    let short = json!({ "video": " https://youtu.be/xyz789 " });
    assert_eq!(
        ran("video-sample", "transcript", short).await,
        Ok(transcript("xyz789"))
    );
    let sentence =
        "Paste the address of a YouTube video, such as https://www.youtube.com/watch?v=...";
    for video in [json!("salons"), json!("https://youtu.be/"), Value::Null] {
        let failed = ran("video-sample", "transcript", json!({ "video": video })).await;
        assert_eq!(
            failed,
            Err((Failure::Permanent, sentence.to_owned())),
            "{video}"
        );
    }
}

#[tokio::test]
async fn the_tenant_connection_needs_its_key_and_answers_nothing() {
    let empty = json!({ "observations": [], "recommendations": [] });
    assert_eq!(
        ran("tenant-connection-fixture", "sample", json!({})).await,
        Ok(empty)
    );
    let fake = ResearchFake::built_in("tenant-connection-fixture").expect("a built-in fake");
    let credentials = &fake.manifest().credentials;
    assert!(credentials.is_complete(&["apiKey"].into()));
    assert!(!credentials.is_complete(&["model"].into()));
}

#[test]
fn each_fake_is_listed_as_the_old_list_listed_its_module() {
    let fake = ResearchFake::built_in("tenant-connection-fixture").expect("a built-in fake");
    let listed = old_provider(&fake.manifest(), true, &|_| Vec::new());
    let expected = json!({
        "id": "tenant-connection-fixture",
        "name": "Tenant connection fixture",
        "capabilities": ["sample"],
        "configured": true,
        "credentialFields": [
            { "name": "apiKey", "label": "API key", "secret": true },
            { "name": "model", "label": "Model", "secret": false }
        ],
        "operations": { "sample": { "description": "Read from a configured connection", "fields": [] } }
    });
    assert_eq!(listed, expected);
    let fake = ResearchFake::built_in("metered-sample").expect("a built-in fake");
    let listed = old_provider(&fake.manifest(), true, &|_| Vec::new());
    let measure = json!({
        "metered": true,
        "metering": "per-call",
        "description": "Measure supplied samples.",
        "fields": [
            { "name": "samples", "label": "Number of samples", "type": "number", "required": true },
            { "name": "term", "label": "Research term", "type": "text", "required": true }
        ]
    });
    assert_eq!(listed["operations"]["measure"], measure);
    assert_eq!(listed["credentialFields"], json!([]));
}
