// SPDX-License-Identifier: Apache-2.0
//! `pinler api` with the built program against a stand-in server: forms, pages, help and every exit code.

use std::net::TcpListener;

use super::support::{KEY, PROJECT, Pinler, Reply, StandIn};
use serde_json::{Value, json};

fn runs(offset: u64, limit: u64) -> Value {
    let total = 5;
    let entries: Vec<Value> = (offset..total.min(offset + limit))
        .map(|index| json!({ "id": format!("run-{index}"), "status": "completed" }))
        .collect();
    Value::Array(entries)
}

fn paged() -> StandIn {
    StandIn::start(|seen| {
        let number = |name: &str| seen.query.get(name).and_then(|value| value.parse().ok());
        let is_runs = seen.path == format!("/v1/projects/{PROJECT}/runs");
        is_runs.then(|| {
            let limit = number("limit").unwrap_or(50);
            Reply::json(200, &runs(number("offset").unwrap_or(0), limit))
        })
    })
}

#[test]
fn a_list_is_a_table_on_request_and_json_elsewhere() {
    let server = StandIn::start(|_| None);
    let pinler = Pinler::signed_in(&server.address);
    let table = pinler.run(&["api", "list-projects", "--table"]);
    assert_eq!(table.code, 0, "{}", table.all());
    let lines: Vec<&str> = table.out.lines().collect();
    assert!(lines[0].starts_with("ID"), "{}", table.out);
    assert!(lines[1].contains("example.com"), "{}", table.out);
    let json = pinler.run(&["api", "list-projects"]);
    assert_eq!(json.json()[0]["domain"], "example.com");
    let ids = pinler.run(&["api", "list-projects", "--quiet"]);
    assert_eq!(ids.out, format!("{PROJECT}\n"));
}

#[test]
fn every_page_is_read() {
    let server = paged();
    let pinler = Pinler::signed_in(&server.address);
    let all = pinler.run(&["api", "list-runs", "--all", "--limit", "2"]);
    assert_eq!(all.code, 0, "{}", all.all());
    assert_eq!(all.json().as_array().map(Vec::len), Some(5));
    let offsets: Vec<String> = server
        .seen()
        .iter()
        .filter(|seen| seen.path.ends_with("/runs"))
        .map(|seen| seen.query["offset"].clone())
        .collect();
    assert_eq!(offsets, ["0", "2", "4"]);
    let lines = pinler.run(&["api", "list-runs", "--all", "--jsonl"]);
    assert_eq!(lines.out.lines().count(), 5);
}

#[test]
fn the_project_is_found_by_its_site() {
    let server = paged();
    let pinler = Pinler::signed_in(&server.address);
    let ran = pinler.run(&[
        "api",
        "GET",
        "/v1/projects/example.com/runs",
        "--limit",
        "1",
    ]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    assert_eq!(ran.json()[0]["id"], "run-0");
}

#[test]
fn every_failure_has_its_exit_code() {
    let server = StandIn::start(|seen| {
        let (_, status) = seen.path.rsplit_once("/runs/")?;
        let status: u16 = status.parse().ok()?;
        let reply = Reply::refused(status, "Because.").header("Retry-After", "60");
        Some(reply)
    });
    let pinler = Pinler::signed_in(&server.address);
    for (status, code, kind) in [
        (400, 2, "usage"),
        (403, 4, "refused"),
        (404, 5, "not_found"),
        (409, 4, "refused"),
        (422, 8, "run_failed"),
        (429, 6, "limit"),
        (500, 7, "server"),
    ] {
        let path = format!("/v1/projects/{PROJECT}/runs/{status}");
        let ran = pinler.run(&["api", "GET", &path, "--json"]);
        assert_eq!(ran.code, code, "{status}: {}", ran.all());
        let error = ran.error();
        assert_eq!(error["error"]["kind"], kind);
        assert_eq!(error["error"]["status"], status);
        assert_eq!(ran.out, "");
    }
}

#[test]
fn a_server_that_cannot_be_reached_is_a_failure_of_the_network() {
    let free = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = format!("http://{}", free.local_addr().expect("an address"));
    drop(free);
    let pinler = Pinler::new(&address);
    let ran = pinler.with(&["api", "list-projects"], &[("PINLER_API_KEY", KEY)], None);
    assert_eq!(ran.code, 7, "{}", ran.all());
    assert!(ran.err.contains("cannot be reached"), "{}", ran.err);
}

#[test]
fn a_broken_answer_is_a_failure_of_the_server() {
    let server = StandIn::start(|seen| {
        (seen.path == "/v1/projects").then(|| Reply::text(200, "application/json", "[{\"id\":"))
    });
    let pinler = Pinler::signed_in(&server.address);
    let ran = pinler.run(&["projects-are-not-a-command"]);
    assert_eq!(ran.code, 2, "{}", ran.all());
    let ran = pinler.run(&["api", "list-projects"]);
    assert_eq!(ran.code, 7, "{}", ran.all());
    assert!(ran.err.contains("not an answer of Pinler"), "{}", ran.err);
}

#[test]
fn the_help_of_an_operation_comes_from_the_document() {
    let server = StandIn::start(|_| None);
    let pinler = Pinler::new(&server.address);
    let ran = pinler.run(&["api", "start-run", "--help", "--table"]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    for part in [
        "POST /v1/projects/{id}/runs",
        "--provider-id",
        "--capability",
        "Example",
        "pinler api start-run",
    ] {
        assert!(ran.out.contains(part), "{part}: {}", ran.out);
    }
    let json = pinler.run(&["api", "start-run", "--help", "--json"]).json();
    assert_eq!(json["name"], "startRun");
    let listed = pinler.run(&["api", "list", "rank", "--json"]).json();
    assert!(listed.as_array().is_some_and(|all| !all.is_empty()));
}

#[test]
fn a_change_that_costs_asks_first_and_a_dry_run_sends_nothing() {
    let server = StandIn::start(|seen| {
        let is_start = seen.method == "POST" && seen.path.ends_with("/runs");
        is_start.then(|| Reply::json(202, &json!({ "id": "run-1", "status": "queued" })))
    });
    let pinler = Pinler::signed_in(&server.address);
    let words = [
        "api",
        "start-run",
        "--project",
        PROJECT,
        "--provider-id",
        "page-audit",
        "--capability",
        "audit",
        "--input.url",
        "https://example.com",
    ];
    let ran = pinler.run(&words);
    assert_eq!(ran.code, 4, "{}", ran.all());
    assert!(ran.err.contains("--yes"), "{}", ran.err);
    let mut dry = words.to_vec();
    dry.push("--dry-run");
    let shown = pinler.run(&dry).json();
    assert_eq!(shown["body"]["input"]["url"], "https://example.com");
    assert!(shown["headers"]["Idempotency-Key"].is_string());
    assert!(!shown.to_string().contains(KEY));
    let is_sent = |seen: &super::support::Seen| seen.method == "POST";
    assert!(!server.seen().iter().any(is_sent));
    let mut agreed = words.to_vec();
    agreed.push("--yes");
    let started = pinler.run(&agreed);
    assert_eq!(started.code, 0, "{}", started.all());
    assert_eq!(started.json()["id"], "run-1");
    let sent: Vec<_> = server.seen().into_iter().filter(is_sent).collect();
    let body = sent[0].body.as_ref().expect("a document");
    assert_eq!(body["providerId"], "page-audit");
    let request_key = sent[0].header("idempotency-key");
    assert!(request_key.is_some_and(|key| key.starts_with("cli-")));
}

#[test]
fn a_wrong_value_is_named_before_anything_is_sent() {
    let server = StandIn::start(|_| None);
    let pinler = Pinler::signed_in(&server.address);
    let ran = pinler.run(&["api", "list-runs", "--limt", "5"]);
    assert_eq!(ran.code, 2, "{}", ran.all());
    assert!(ran.err.contains("--limit"), "{}", ran.err);
    let ran = pinler.run(&["api", "no-such-thing"]);
    assert_eq!(ran.code, 5, "{}", ran.all());
}

#[test]
fn a_shell_gets_its_completion() {
    let pinler = Pinler::new("http://127.0.0.1:9");
    let ran = pinler.run(&["completion", "bash"]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    assert!(ran.out.contains("pinler"));
}
