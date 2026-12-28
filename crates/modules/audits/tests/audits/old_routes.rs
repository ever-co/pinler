// SPDX-License-Identifier: Apache-2.0
//! The three routes of the old audit history against the answers the old code recorded.
//!
//! Every refusal of a request (400) and every refusal of a project or an audit nobody has here (404) is asked again and
//! must answer the same status with the same sentence. The other cases differ by design, and are left out by name or by
//! kind:
//!
//! - every answer of 200 and every refusal of 409: their audits are runs of the old table, and the view reads crawls;
//! - the two cases without a credential: the guard of the new server answers them;
//! - the year 9999: the old code failed on it, the view answers it.

use serde_json::{Value, json};

use crate::crawl::crawl;
use crate::support::{PROJECT, start};

const ROUTES: [&str; 3] = [
    include_str!("../../../../../tests/golden/audits/routes-history.json"),
    include_str!("../../../../../tests/golden/audits/routes-comparison.json"),
    include_str!("../../../../../tests/golden/audits/routes-campaign.json"),
];

/// The cases that answer otherwise here, by name.
const DIFFERENT: [&str; 3] = [
    "refusal: no credential",
    "refusal: a key nobody has",
    "dates: the year 9999",
];

#[tokio::test]
async fn the_old_routes_refuse_as_they_always_did() {
    let running = start().await;
    let mut asked = 0;
    for file in ROUTES {
        let file: Value = serde_json::from_str(file).expect("cases");
        for case in file["cases"].as_array().expect("cases") {
            let input = &case["input"][0];
            let name = input["name"].as_str().expect("a name");
            let status = case["output"]["status"].as_u64().expect("a status");
            if DIFFERENT.contains(&name) || !matches!(status, 400 | 404) {
                continue;
            }
            let caller = match input["as"].as_str() {
                Some("alpha") => "owner acme",
                Some("beta") => "owner birch",
                other => panic!("{name}: no caller {other:?}"),
            };
            let path = input["path"].as_str().expect("a path");
            let request = match input["query"].as_str() {
                Some(query) => format!("GET {path}?{query}"),
                None => format!("GET {path}"),
            };
            let (got, answer) = running.send(caller, &request, None).await;
            let expected = (status, case["output"]["body"]["message"].clone());
            assert_eq!(
                (u64::from(got.as_u16()), answer["message"].clone()),
                expected,
                "{name}"
            );
            asked += 1;
        }
    }
    assert_eq!(asked, 93, "every refusal of 400 and 404 is asked");
}

#[tokio::test]
async fn the_old_routes_show_the_crawls() {
    let running = start().await;
    let first = crawl(&running).await;
    running.work().await;
    running.site.fix_plain();
    running.later(time::Duration::minutes(5));
    let second = crawl(&running).await;
    running.work().await;
    let history = running
        .done(
            "owner acme",
            &format!("GET /v1/projects/{PROJECT}/audit-history"),
            None,
        )
        .await;
    let ids: Vec<&Value> = history["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| &item["id"])
        .collect();
    assert_eq!(ids, [&json!(second), &json!(first)]);
    let newest = &history["items"][0];
    assert_eq!(
        (newest["status"].clone(), newest["coverage"].clone()),
        (json!("completed"), json!("partial"))
    );
    assert_eq!(newest["scope"]["startUrl"], "https://shop.test/");
    assert_eq!(newest["unavailable"], 1, "the page that answers 404");
    assert_eq!(
        (newest["inspected"].clone(), newest["findings"].clone()),
        (json!(5), json!(2))
    );
    let path =
        format!("GET /v1/projects/{PROJECT}/audit-history/{first}/compare/{second}?limit=50");
    let compared = running.done("owner acme", &path, None).await;
    assert_eq!(compared["totalPages"], 7);
    let pages = compared["pages"].as_array().expect("pages");
    let plain = pages
        .iter()
        .find(|page| page["url"] == "https://shop.test/plain")
        .expect("the page");
    assert_eq!(plain["findings"][0]["state"], "no-longer-reported");
    let wrong_order = format!("GET /v1/projects/{PROJECT}/audit-history/{second}/compare/{first}");
    let (status, answer) = running.send("owner acme", &wrong_order, None).await;
    assert_eq!(
        (status.as_u16(), answer["message"].clone()),
        (409, json!("Select an earlier baseline and a later audit."))
    );
    let path = format!("GET /v1/projects/{PROJECT}/audit-campaign?anchorRunId={second}");
    let campaign = running.done("owner acme", &path, None).await;
    let newest = &campaign["items"][0];
    assert_eq!(newest["comparison"]["baselineRunId"], json!(first));
    let counts = (
        newest["comparison"]["newlyReported"].clone(),
        newest["comparison"]["noLongerReported"].clone(),
    );
    assert_eq!(counts, (json!(0), json!(1)));
    assert_eq!(campaign["items"][1]["comparison"], Value::Null);
}
