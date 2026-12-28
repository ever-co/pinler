// SPDX-License-Identifier: Apache-2.0
//! The toolbox with the built program: a server without one, the search, the price and a run that is followed.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::json;

use super::support::{Pinler, Reply, Seen, StandIn};

fn with_toolbox() -> StandIn {
    let looks = Arc::new(AtomicUsize::new(0));
    StandIn::start(move |seen: &Seen| {
        let answer = match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/openapi.yaml") => json!({
                "openapi": "3.1.0",
                "paths": { "/v1/toolbox/tools": { "get": {
                    "operationId": "findTools",
                    "parameters": [{ "name": "q", "in": "query", "schema": { "type": "string" } }],
                }}},
            }),
            ("GET", "/v1/toolbox/tools") => json!([
                { "id": "search.serp", "title": "Search results", "about": "The results of a search.", "costFromUsd": 0.4, "needsKey": false },
            ]),
            ("GET", "/v1/toolbox/tools/search.serp" | "/v1/toolbox/tools/search.credits") => {
                json!({ "tool": { "id": seen.path.trim_start_matches("/v1/toolbox/tools/") } })
            }
            ("GET", "/v1/toolbox/jobs/email.find" | "/v1/toolbox/jobs/seo.keywords.find") => {
                json!({ "job": { "id": seen.path.trim_start_matches("/v1/toolbox/jobs/") } })
            }
            ("POST", "/v1/toolbox/jobs/email.find/runs") => {
                json!({ "id": "t3", "tool": "example.email-find", "job": "email.find", "state": "found", "result": { "email": "jane.roe@example.com" } })
            }
            ("POST", "/v1/toolbox/tools/search.credits/price") => {
                json!({ "mostUsd": null, "mostOwn": [], "most": [{ "amount": 3, "unit": "credits" }], "waits": false, "longestSeconds": 30 })
            }
            ("POST", "/v1/toolbox/tools/search.serp/price") => {
                json!({ "mostUsd": 0.4, "mostOwn": [], "most": [{ "amount": 1, "unit": "call" }], "waits": false, "longestSeconds": 30 })
            }
            ("POST", "/v1/toolbox/tools/search.serp/runs") => {
                return Some(Reply::json(
                    202,
                    &json!({ "id": "t1", "tool": "search.serp", "state": "working" }),
                ));
            }
            ("POST", "/v1/toolbox/jobs/seo.keywords.find/runs") => {
                return Some(Reply::json(
                    202,
                    &json!({ "id": "t2", "tool": "search.keywords", "job": "seo.keywords.find", "state": "working" }),
                ));
            }
            ("GET", "/v1/toolbox/runs/t1") => {
                let state = if looks.fetch_add(1, Ordering::SeqCst) == 0 {
                    "working"
                } else {
                    "found"
                };
                json!({ "id": "t1", "tool": "search.serp", "state": state, "result": { "results": [{ "title": "Example", "url": "https://example.com/" }] } })
            }
            _ => return None,
        };
        Some(Reply::json(200, &answer))
    })
}

#[test]
fn a_server_without_a_toolbox_says_so() {
    let server = StandIn::start(|_| None);
    let pinler = Pinler::signed_in(&server.address);
    for words in [
        &["tools", "search", "serp"][..],
        &["run", "search.serp", "--query", "crm"],
    ] {
        let ran = pinler.run(words);
        assert_eq!(ran.code, 5, "{}", ran.all());
        assert!(ran.err.contains("no toolbox yet"), "{}", ran.err);
    }
}

#[test]
fn tools_are_found_by_their_words() {
    let server = with_toolbox();
    let pinler = Pinler::signed_in(&server.address);
    let ran = pinler.run(&["tools", "search", "search", "results", "--table"]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    assert!(ran.out.contains("search.serp"), "{}", ran.out);
    let asked = server
        .seen()
        .into_iter()
        .find(|seen| seen.path == "/v1/toolbox/tools")
        .expect("asked");
    assert_eq!(asked.query["q"], "search results");
}

#[test]
fn a_run_that_costs_asks_and_is_followed() {
    let server = with_toolbox();
    let pinler = Pinler::signed_in(&server.address);
    let refused = pinler.run(&["run", "search.serp", "--query", "crm"]);
    assert_eq!(refused.code, 4, "{}", refused.all());
    assert!(refused.err.contains("0.4 USD"), "{}", refused.err);
    let ran = pinler.run(&[
        "run",
        "search.serp",
        "--query",
        "crm",
        "--max-price",
        "1",
        "--yes",
        "--json",
    ]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    assert_eq!(
        ran.json()["result"]["results"][0]["url"],
        "https://example.com/"
    );
    let started = server
        .seen()
        .into_iter()
        .find(|seen| seen.path.ends_with("/runs"))
        .expect("started");
    assert_eq!(started.body, Some(json!({ "input": { "query": "crm" } })));
    assert!(started.header("idempotency-key").is_some());
    let dearer = pinler.run(&[
        "run",
        "search.serp",
        "--query",
        "crm",
        "--max-price",
        "0.1",
        "--yes",
    ]);
    assert_eq!(dearer.code, 6, "{}", dearer.all());
    assert!(
        dearer.err.contains("more than --max-price"),
        "{}",
        dearer.err
    );
}

#[test]
fn a_price_known_only_in_credits_is_asked_and_never_passes_a_highest_price() {
    let server = with_toolbox();
    let pinler = Pinler::signed_in(&server.address);
    let refused = pinler.run(&["run", "search.credits", "--query", "crm"]);
    assert_eq!(refused.code, 4, "{}", refused.all());
    assert!(refused.err.contains("3 credits"), "{}", refused.err);
    let held = pinler.run(&[
        "run",
        "search.credits",
        "--query",
        "crm",
        "--max-price",
        "5",
        "--yes",
    ]);
    assert_eq!(held.code, 6, "{}", held.all());
    assert!(held.err.contains("no price in US dollars"), "{}", held.err);
    let started = server
        .seen()
        .into_iter()
        .any(|seen| seen.path.ends_with("/runs"));
    assert!(!started, "nothing ran");
}

#[test]
fn a_job_takes_the_highest_price_and_may_go_on_alone() {
    let server = with_toolbox();
    let pinler = Pinler::signed_in(&server.address);
    let ran = pinler.run(&[
        "run",
        "seo.keywords.find",
        "--seed",
        "crm",
        "--max-price",
        "2",
        "--no-wait",
        "--json",
    ]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    assert_eq!(ran.json()["state"], "working");
    let started = server
        .seen()
        .into_iter()
        .find(|seen| seen.path.ends_with("/runs"))
        .expect("started");
    assert_eq!(
        started.body,
        Some(json!({ "input": { "seed": "crm" }, "mostUsd": 2.0 }))
    );
}

#[test]
fn a_job_named_by_two_words_is_a_job() {
    let server = with_toolbox();
    let pinler = Pinler::signed_in(&server.address);
    let shown = pinler.run(&["tools", "show", "email.find", "--json"]);
    assert_eq!(shown.code, 0, "{}", shown.all());
    assert_eq!(shown.json()["job"]["id"], "email.find");
    let ran = pinler.run(&[
        "run",
        "email.find",
        "--fullName",
        "Jane Roe",
        "--domain",
        "example.com",
        "--json",
    ]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    assert_eq!(ran.json()["result"]["email"], "jane.roe@example.com");
    let started = server
        .seen()
        .into_iter()
        .find(|seen| seen.path.ends_with("/runs"))
        .expect("started");
    assert_eq!(started.path, "/v1/toolbox/jobs/email.find/runs");
}

#[test]
fn a_name_that_is_neither_a_tool_nor_a_job_is_said_plainly() {
    let server = with_toolbox();
    let pinler = Pinler::signed_in(&server.address);
    for words in [
        &["tools", "show", "nothing.here"][..],
        &["run", "nothing.here", "--domain", "example.com"],
    ] {
        let ran = pinler.run(words);
        assert_eq!(ran.code, 5, "{}", ran.all());
        assert!(
            ran.err
                .contains("There is no tool or job named nothing.here."),
            "{}",
            ran.err
        );
    }
    let started = server.seen().into_iter().any(|seen| seen.method == "POST");
    assert!(!started, "nothing ran");
}

const PURPOSE: &str = "Find the work addresses of buyers who asked us for a demo.";

fn with_people_search() -> StandIn {
    StandIn::start(|seen: &Seen| {
        let switch = json!({
            "on": true,
            "purpose": PURPOSE,
            "changes": [{ "on": true, "purpose": PURPOSE, "changedBy": "person:7", "changedAt": "2026-12-21T10:00:00.000Z" }],
        });
        let answer = match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/openapi.yaml") => json!({
                "openapi": "3.1.0",
                "paths": { "/v1/toolbox/tools": { "get": { "operationId": "findTools" } } },
            }),
            ("GET" | "PUT", "/v1/toolbox/people-search") => switch,
            _ => return None,
        };
        Some(Reply::json(200, &answer))
    })
}

#[test]
fn an_owner_turns_people_search_on_with_its_purpose() {
    let server = with_people_search();
    let pinler = Pinler::signed_in(&server.address);
    let without = pinler.run(&["tools", "people", "on"]);
    assert_eq!(without.code, 2, "{}", without.all());
    let ran = pinler.run(&["tools", "people", "on", "--purpose", PURPOSE, "--table"]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    assert!(ran.out.contains("People search is on."), "{}", ran.out);
    assert!(ran.out.contains("person:7"), "{}", ran.out);
    let sent = server.seen().into_iter().find(|seen| seen.method == "PUT");
    let sent = sent.expect("sent");
    assert_eq!(sent.body, Some(json!({ "on": true, "purpose": PURPOSE })));
    let read = pinler.run(&["tools", "people", "--json"]);
    assert_eq!(read.code, 0, "{}", read.all());
    assert_eq!(read.json()["on"], json!(true));
}

#[test]
fn the_rest_of_the_toolbox_is_a_verb_of_pinler_toolbox() {
    let server = StandIn::start(|seen: &Seen| {
        let answer = match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/openapi.yaml") => {
                let document = include_str!("../../../../contracts/openapi/pinler-api.v1.json");
                return Some(Reply::text(200, "application/yaml", document));
            }
            ("GET", "/v1/toolbox/budget") => {
                json!({ "limits": [], "spentTodayUsd": 0.25, "spentThisMonthUsd": 1.5 })
            }
            ("PUT", "/v1/toolbox/connections/social") => {
                json!({ "service": "social", "title": "Social", "connected": true, "canRun": true, "fields": [] })
            }
            _ => return None,
        };
        Some(Reply::json(200, &answer))
    });
    let pinler = Pinler::signed_in(&server.address);
    let listed = pinler.run(&["toolbox", "--json"]);
    assert_eq!(listed.code, 0, "{}", listed.all());
    let listed = listed.json();
    let names: Vec<&str> = listed
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| one["command"].as_str())
        .collect();
    for wanted in [
        "toolbox runs",
        "toolbox budget",
        "toolbox recipes",
        "toolbox connect",
    ] {
        assert!(names.contains(&wanted), "{names:?}");
    }
    let budget = pinler.run(&["toolbox", "budget", "--json"]);
    assert_eq!(budget.code, 0, "{}", budget.all());
    assert_eq!(budget.json()["spentTodayUsd"], 0.25);
    let fields = r#"{"server":"https://social.example"}"#;
    let connected = pinler.run(&[
        "toolbox", "connect", "social", "--fields", fields, "--yes", "--json",
    ]);
    assert_eq!(connected.code, 0, "{}", connected.all());
    let sent = server.seen().into_iter().find(|seen| seen.method == "PUT");
    let sent = sent.expect("sent");
    assert_eq!(
        sent.body,
        Some(json!({ "fields": { "server": "https://social.example" } }))
    );
}

#[test]
fn the_result_of_a_run_is_written_as_the_file_the_server_sent() {
    const RUN: &str = "0193f3a2-7c4d-7e00-8000-000000000001";
    let csv = "url,text\nhttps://harbor-cafe.example.com/menu,Menu\n";
    let server = StandIn::start(move |seen: &Seen| {
        let path = format!("/v1/toolbox/runs/{RUN}/file");
        match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/openapi.yaml") => {
                let document = include_str!("../../../../contracts/openapi/pinler-api.v1.json");
                Some(Reply::text(200, "application/yaml", document))
            }
            ("GET", asked) if asked == path => {
                let is_csv = seen.query.get("form").map(String::as_str) == Some("csv");
                let (kind, ending, body) = if is_csv {
                    ("text/csv; charset=utf-8", "csv", csv.to_owned())
                } else {
                    let rows =
                        json!([{ "url": "https://harbor-cafe.example.com/menu", "text": "Menu" }]);
                    (
                        "application/json",
                        "json",
                        serde_json::to_string_pretty(&rows).expect("text"),
                    )
                };
                let name = format!("attachment; filename=\"run-{RUN}.{ending}\"");
                Some(Reply::text(200, kind, body).header("Content-Disposition", &name))
            }
            _ => None,
        }
    });
    let pinler = Pinler::signed_in(&server.address);
    let written = pinler.run(&["toolbox", "file", RUN, "--form", "csv"]);
    assert_eq!(written.code, 0, "{}", written.all());
    assert_eq!(written.out, csv);
    let written = pinler.run(&["toolbox", "file", RUN]);
    assert_eq!(written.code, 0, "{}", written.all());
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&written.out).expect("JSON"),
        json!([{ "url": "https://harbor-cafe.example.com/menu", "text": "Menu" }])
    );
    assert!(written.out.starts_with("[\n  {"), "{}", written.out);
}
