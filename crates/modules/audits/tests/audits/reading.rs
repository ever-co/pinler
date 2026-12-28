// SPDX-License-Identifier: Apache-2.0
//! What a person and an agent read of a crawl: pages, one page with its links, how to fix an issue, link ideas, rules.

use serde_json::{Value, json};

use crate::crawl::crawl;
use crate::support::start;

const OWNER: &str = "owner acme";

fn path_of(value: &Value) -> &str {
    value
        .as_str()
        .expect("an address")
        .trim_start_matches("https://shop.test")
}

#[tokio::test]
async fn the_pages_table_filters_and_one_page_shows_its_links() {
    let running = start().await;
    let id = crawl(&running).await;
    running.work().await;
    let found = running
        .done(
            OWNER,
            &format!("GET /v1/crawls/{id}/pages?search=coats"),
            None,
        )
        .await;
    assert_eq!(found["total"], 1);
    let coats = &found["items"][0];
    assert_eq!(
        (path_of(&coats["address"]), coats["status"].clone()),
        ("/coats", json!(200))
    );
    assert_eq!(
        (coats["linksIn"].clone(), coats["linksOut"].clone()),
        (json!(2), json!(2))
    );
    let missing = running
        .done(
            OWNER,
            &format!("GET /v1/crawls/{id}/pages?status=404"),
            None,
        )
        .await;
    assert_eq!(path_of(&missing["items"][0]["address"]), "/gone");
    let place = coats["place"].as_i64().expect("a place");
    let page = running
        .done(OWNER, &format!("GET /v1/crawls/{id}/pages/{place}"), None)
        .await;
    let out: Vec<&str> = page["linksOut"]
        .as_array()
        .expect("links")
        .iter()
        .map(|link| path_of(&link["address"]))
        .collect();
    assert_eq!(out, ["/", "/gone"]);
    let mut from: Vec<&str> = page["linksIn"]
        .as_array()
        .expect("links")
        .iter()
        .map(|link| path_of(&link["address"]))
        .collect();
    from.sort_unstable();
    assert_eq!(from, ["/", "/boots"]);
    let rules: Vec<&Value> = page["issues"]
        .as_array()
        .expect("issues")
        .iter()
        .map(|issue| &issue["rule"])
        .collect();
    assert_eq!(rules, [&json!("title-duplicate")]);
    let away = running
        .send(OWNER, &format!("GET /v1/crawls/{id}/pages/99"), None)
        .await;
    assert_eq!(away.0.as_u16(), 404);
}

#[tokio::test]
async fn an_issue_comes_with_its_fix_for_a_person_and_an_agent() {
    let running = start().await;
    let id = crawl(&running).await;
    running.work().await;
    let errors = running
        .done(
            OWNER,
            &format!("GET /v1/crawls/{id}/issues?severity=error"),
            None,
        )
        .await;
    let issue = &errors["items"][0];
    assert_eq!(
        (issue["rule"].clone(), issue["group"].clone()),
        (json!("title-missing"), json!("titles"))
    );
    let key = issue["key"].as_str().expect("a key");
    let asked = format!(
        "GET /v1/crawls/{id}/issues/fix?key={}",
        key.replace(' ', "%20")
            .replace(':', "%3A")
            .replace('/', "%2F")
    );
    let fix = running.done(OWNER, &asked, None).await;
    assert_eq!(fix["fix"], "Write one title for each page.");
    let prompt = fix["prompt"].as_str().expect("a prompt");
    assert!(
        prompt.starts_with(
            "Fix this problem of the page https://shop.test/plain: The rule title-missing."
        ),
        "{prompt}"
    );
    let all = running
        .done(OWNER, &format!("GET /v1/crawls/{id}/issues"), None)
        .await;
    let severities: Vec<&Value> = all["items"]
        .as_array()
        .expect("issues")
        .iter()
        .map(|issue| &issue["severity"])
        .collect();
    assert_eq!(
        severities,
        [&json!("error"), &json!("warning"), &json!("warning")]
    );
    let ideas = running
        .done(OWNER, &format!("GET /v1/crawls/{id}/link-ideas"), None)
        .await;
    assert_eq!(
        ideas,
        json!([{
            "from": "https://shop.test/coats",
            "to": "https://shop.test/boots",
            "shared": ["boots", "winter"]
        }]),
        "found once, when the crawl ended"
    );
    let boots = "https%3A%2F%2Fshop.test%2Fboots";
    let linking_here = running
        .done(
            OWNER,
            &format!("GET /v1/crawls/{id}/link-ideas?to={boots}"),
            None,
        )
        .await;
    assert_eq!(
        linking_here, ideas,
        "the pages that could link to the boots"
    );
    let linking_from = running
        .done(
            OWNER,
            &format!("GET /v1/crawls/{id}/link-ideas?from={boots}"),
            None,
        )
        .await;
    assert_eq!(linking_from, json!([]), "the boots could link to no page");
    let rules = running.done(OWNER, "GET /v1/audit-rules", None).await;
    let ids: Vec<&Value> = rules
        .as_array()
        .expect("rules")
        .iter()
        .map(|rule| &rule["id"])
        .collect();
    assert_eq!(ids, [&json!("title-duplicate"), &json!("title-missing")]);
}

#[tokio::test]
async fn a_key_reads_and_another_workspace_sees_nothing() {
    let running = start().await;
    let id = crawl(&running).await;
    running.work().await;
    let read = running
        .done("key acme", &format!("GET /v1/crawls/{id}"), None)
        .await;
    assert_eq!(read["state"], "done");
    let stranger = running
        .send("owner birch", &format!("GET /v1/crawls/{id}"), None)
        .await;
    assert_eq!(stranger.0.as_u16(), 404, "{}", stranger.1);
    let deleted = running
        .done(OWNER, &format!("DELETE /v1/crawls/{id}"), None)
        .await;
    assert_eq!(deleted["id"], json!(id));
    assert_eq!(
        running.rows("audits_pages", "place").await,
        Vec::<Value>::new()
    );
    assert_eq!(
        running.rows("audits_issues", "key").await,
        Vec::<Value>::new()
    );
}
