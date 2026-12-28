// SPDX-License-Identifier: Apache-2.0
//! A crawl from its start to its end: rounds, issues, health, the comparison with the crawl before, the event.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use ever_pinler_core::name::JobKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_jobs::NewJob;
use serde_json::{Value, json};
use time::Duration;

use crate::support::{PROJECT, Running, acme, start};

const OWNER: &str = "owner acme";

/// Starts a crawl of the shop that reads fast.
pub async fn crawl(running: &Running) -> String {
    let path = format!("POST /v1/projects/{PROJECT}/crawls");
    let body = json!({ "pauseMs": 100, "parallel": 4 });
    let started = running.done(OWNER, &path, Some(body)).await;
    assert_eq!(started["state"], "running");
    started["id"].as_str().expect("an id").to_owned()
}

fn paths(items: &Value, field: &str) -> Vec<String> {
    let items = items.as_array().expect("a list");
    let addresses = items
        .iter()
        .map(|item| item[field].as_str().expect("an address"));
    let mut paths: Vec<String> = addresses
        .map(|address| address.trim_start_matches("https://shop.test").to_owned())
        .collect();
    paths.sort();
    paths
}

/// The issues of a crawl as rule and path, with their change.
pub async fn issues(running: &Running, crawl: &str, change: &str) -> Vec<(String, String)> {
    let path = format!("GET /v1/crawls/{crawl}/issues?change={change}");
    let found = running.done(OWNER, &path, None).await;
    let items = found["items"].as_array().expect("a list");
    let mut issues: Vec<(String, String)> = items
        .iter()
        .map(|item| {
            let path = item["address"]
                .as_str()
                .expect("an address")
                .trim_start_matches("https://shop.test");
            (
                item["rule"].as_str().expect("a rule").to_owned(),
                path.to_owned(),
            )
        })
        .collect();
    issues.sort();
    issues
}

fn pair(rule: &str, path: &str) -> (String, String) {
    (rule.to_owned(), path.to_owned())
}

#[tokio::test]
async fn a_crawl_reads_the_site_and_finds_its_issues() {
    let running = start().await;
    let id = crawl(&running).await;
    assert!(running.work().await >= 2, "a round, then the end");
    let ended = running
        .done(OWNER, &format!("GET /v1/crawls/{id}"), None)
        .await;
    assert_eq!(ended["state"], "done", "{ended}");
    assert_eq!(
        (ended["errors"].clone(), ended["warnings"].clone()),
        (json!(1), json!(2))
    );
    let pages = running
        .done(OWNER, &format!("GET /v1/crawls/{id}/pages"), None)
        .await;
    let read = paths(&pages["items"], "address");
    assert_eq!(
        read,
        [
            "/", "/boots", "/coats", "/gone", "/orphan", "/plain", "/private"
        ]
    );
    assert_eq!(pages["total"], 7);
    let new = issues(&running, &id, "new").await;
    let expected = [
        pair("title-duplicate", "/boots"),
        pair("title-duplicate", "/coats"),
        pair("title-missing", "/plain"),
    ];
    assert_eq!(new, expected);
    // The rules for crawlers keep it out of /private, it asks only the shop, and it says who it is every time.
    let asked = running.site.asked();
    assert!(
        asked
            .iter()
            .all(|(address, _)| address.starts_with("https://shop.test/")),
        "{asked:?}"
    );
    assert!(
        !asked
            .iter()
            .any(|(address, _)| address.ends_with("/private"))
    );
    assert!(
        asked.iter().all(|(_, agent)| agent.contains("EverPinler")),
        "{asked:?}"
    );
    let events = running.rows("host_events", "occurred_at").await;
    let ended_events: Vec<&Value> = events
        .iter()
        .filter(|event| event["event_type"] == "audits.crawl.ended.v1")
        .collect();
    assert_eq!(ended_events.len(), 1);
    let data = &ended_events[0]["data"];
    assert_eq!(
        (
            data["end"].clone(),
            data["errors"].clone(),
            data["new"].clone()
        ),
        (json!("done"), json!(1), json!(3))
    );
    assert_eq!(data["health"], ended["health"]);
}

#[tokio::test]
async fn the_next_crawl_says_which_issues_are_new_open_or_fixed() {
    let running = start().await;
    let first = crawl(&running).await;
    running.work().await;
    running.site.fix_plain();
    running.later(Duration::minutes(5));
    let second = crawl(&running).await;
    running.work().await;
    assert_eq!(issues(&running, &second, "new").await, []);
    let open = [
        pair("title-duplicate", "/boots"),
        pair("title-duplicate", "/coats"),
    ];
    assert_eq!(issues(&running, &second, "open").await, open);
    assert_eq!(
        issues(&running, &second, "fixed").await,
        [pair("title-missing", "/plain")]
    );
    let before = running
        .done(OWNER, &format!("GET /v1/crawls/{first}"), None)
        .await;
    let after = running
        .done(OWNER, &format!("GET /v1/crawls/{second}"), None)
        .await;
    assert!(
        after["health"].as_i64() > before["health"].as_i64(),
        "{before} {after}"
    );
    let health = running
        .done(
            OWNER,
            &format!("GET /v1/projects/{PROJECT}/site-health"),
            None,
        )
        .await;
    let trend = health["trend"].as_array().expect("a trend");
    let points: Vec<&Value> = trend.iter().map(|point| &point["crawl"]).collect();
    assert_eq!(points, [&json!(first), &json!(second)]);
    assert_eq!(health["last"]["id"], json!(second));
    assert_eq!(
        health["groups"],
        json!([{ "group": "titles", "errors": 0, "warnings": 2, "notices": 0 }])
    );
    assert!(
        health["formula"]
            .as_str()
            .expect("a formula")
            .starts_with("Every HTML page")
    );
}

#[tokio::test]
async fn a_paused_crawl_goes_on_where_it_stopped() {
    let running = start().await;
    let id = crawl(&running).await;
    let paused = running
        .done(OWNER, &format!("POST /v1/crawls/{id}/pause"), None)
        .await;
    assert_eq!(paused["state"], "paused");
    running.work().await;
    let still = running
        .done(OWNER, &format!("GET /v1/crawls/{id}"), None)
        .await;
    assert_eq!(
        (still["state"].clone(), still["pages"].clone()),
        (json!("paused"), json!(0))
    );
    let resumed = running
        .done(OWNER, &format!("POST /v1/crawls/{id}/resume"), None)
        .await;
    assert_eq!(resumed["state"], "running");
    running.work().await;
    let ended = running
        .done(OWNER, &format!("GET /v1/crawls/{id}"), None)
        .await;
    assert_eq!(
        (ended["state"].clone(), ended["pages"].clone()),
        (json!("done"), json!(7))
    );
}

#[tokio::test]
async fn a_stopped_crawl_ends_with_the_pages_it_read() {
    let running = start().await;
    let id = crawl(&running).await;
    let stopping = running
        .done(OWNER, &format!("POST /v1/crawls/{id}/stop"), None)
        .await;
    assert_eq!(stopping["state"], "stopping");
    running.work().await;
    let ended = running
        .done(OWNER, &format!("GET /v1/crawls/{id}"), None)
        .await;
    let seen = (
        ended["state"].clone(),
        ended["pages"].clone(),
        ended["health"].clone(),
    );
    assert_eq!(seen, (json!("stopped"), json!(0), Value::Null));
    assert_eq!(running.site.asked(), []);
    let again = running
        .send(OWNER, &format!("POST /v1/crawls/{id}/resume"), None)
        .await;
    assert_eq!(again.0.as_u16(), 409, "{}", again.1);
    let next = crawl(&running).await;
    assert_ne!(next, id, "a stopped crawl lets the next one start");
}

#[tokio::test]
async fn a_round_that_runs_twice_writes_once() {
    let running = start().await;
    let id = crawl(&running).await;
    // A second job of the same round, as a restart leaves one behind.
    let scope = TenantScope::for_workspace(acme());
    let txn = running.context().txn(&scope).await.expect("a transaction");
    let crawl_id = id.parse().expect("a crawl");
    let job =
        NewJob::about(JobKind::from_static("crawl-round"), crawl_id).key(format!("{id}:again"));
    running
        .context()
        .jobs()
        .add(&txn, job)
        .await
        .expect("queued");
    txn.commit().await.expect("committed");
    running.work().await;
    assert_eq!(running.rows("audits_pages", "place").await.len(), 7);
    let ended = running
        .done(OWNER, &format!("GET /v1/crawls/{id}"), None)
        .await;
    assert_eq!(
        (
            ended["state"].clone(),
            ended["errors"].clone(),
            ended["warnings"].clone()
        ),
        (json!("done"), json!(1), json!(2))
    );
}

#[tokio::test]
async fn a_crawl_at_its_page_limit_ends_cut_and_lets_its_frontier_go() {
    let running = start().await;
    let path = format!("POST /v1/projects/{PROJECT}/crawls");
    let body = json!({ "pauseMs": 100, "mostPages": 2 });
    running.done(OWNER, &path, Some(body)).await;
    let attempts = running.work().await;
    assert!(attempts < 10, "the crawl ends: {attempts} rounds");
    let rows = running.rows("audits_crawls", "created_at").await;
    let row = &rows[0];
    let seen = (
        row["state"].clone(),
        row["pages"].clone(),
        row["is_cut"].clone(),
        row["frontier"].clone(),
    );
    assert_eq!(seen, (json!("done"), json!(2), json!(true), Value::Null));
    assert!(row["waiting"].is_i64(), "{row}");
}

/// Starts a crawl of the shop with more of a plan.
async fn crawl_with(running: &Running, plan: Value) -> String {
    let path = format!("POST /v1/projects/{PROJECT}/crawls");
    let mut body = json!({ "pauseMs": 100, "parallel": 4 });
    if let (Some(body), Some(plan)) = (body.as_object_mut(), plan.as_object()) {
        body.extend(plan.clone());
    }
    let started = running.done(OWNER, &path, Some(body)).await;
    started["id"].as_str().expect("an id").to_owned()
}

#[tokio::test]
async fn a_crawl_stopped_early_fixes_nothing_it_did_not_read() {
    let running = start().await;
    crawl(&running).await;
    running.work().await;
    running.later(Duration::minutes(5));
    let second = crawl(&running).await;
    running
        .done(OWNER, &format!("POST /v1/crawls/{second}/stop"), None)
        .await;
    running.work().await;
    assert_eq!(issues(&running, &second, "fixed").await, []);
    let events = running.rows("host_events", "occurred_at").await;
    let last = events
        .iter()
        .rev()
        .find(|event| event["event_type"] == "audits.crawl.ended.v1")
        .expect("an event");
    assert_eq!(
        (last["data"]["end"].clone(), last["data"]["fixed"].clone()),
        (json!("stopped"), json!(0))
    );
}

#[tokio::test]
async fn an_issue_of_the_whole_site_is_fixed_only_between_two_whole_crawls() {
    let running = start().await;
    crawl(&running).await;
    running.work().await;
    running.site.fix_plain();
    running.site.set(
        "/coats",
        200,
        "<title>Warm coats</title><p>Warm coats.</p><a href=\"/\">Home</a>",
    );
    running.later(Duration::minutes(5));
    // One request at a time: the links of the home page come before the page only the sitemap names.
    let cut = crawl_with(&running, json!({ "mostPages": 4, "parallel": 1 })).await;
    running.work().await;
    assert_eq!(
        issues(&running, &cut, "fixed").await,
        [pair("title-missing", "/plain")],
        "a page it read is fixed, a duplicate across the site waits for a whole crawl"
    );
    running.later(Duration::minutes(5));
    let whole = crawl(&running).await;
    running.work().await;
    let fixed = issues(&running, &whole, "fixed").await;
    assert_eq!(fixed, [], "the crawl before was cut");
}

#[tokio::test]
async fn crawls_of_other_patterns_are_not_compared() {
    let running = start().await;
    crawl(&running).await;
    running.work().await;
    running.later(Duration::minutes(5));
    let other = crawl_with(&running, json!({ "exclude": ["/boots"] })).await;
    running.work().await;
    assert_eq!(
        issues(&running, &other, "new").await,
        [pair("title-missing", "/plain")]
    );
    assert_eq!(issues(&running, &other, "open").await, []);
    assert_eq!(issues(&running, &other, "fixed").await, []);
}

#[tokio::test]
async fn the_links_of_old_crawls_are_let_go() {
    let running = start().await;
    let mut ids = Vec::new();
    for _ in 0..4 {
        ids.push(crawl(&running).await);
        running.work().await;
        running.later(Duration::minutes(5));
    }
    let links = running.rows("audits_links", "crawl_id").await;
    let kept: BTreeSet<&str> = links
        .iter()
        .filter_map(|link| link["crawl_id"].as_str())
        .collect();
    let newest: BTreeSet<&str> = ids[1..].iter().map(String::as_str).collect();
    assert_eq!(kept, newest, "the three newest crawls keep their links");
    assert_eq!(running.rows("audits_pages", "place").await.len(), 4 * 7);
}

#[tokio::test]
async fn a_page_keeps_a_bounded_number_of_links_to_other_sites() {
    let running = start().await;
    let away = (0..150).fold(String::new(), |mut links, number| {
        let _ = write!(links, "<a href=\"https://away{number}.test/\">Away</a>");
        links
    });
    let home = format!("<title>Shop</title><a href=\"/boots\">Boots</a>{away}");
    running.site.set("/", 200, &home);
    crawl(&running).await;
    running.work().await;
    let links = running.rows("audits_links", "from_place").await;
    let away = links.iter().filter(|link| link["inside"] == json!(false));
    assert_eq!(away.count(), 100);
}
