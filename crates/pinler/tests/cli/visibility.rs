// SPDX-License-Identifier: Apache-2.0
//! `pinler visibility` with the built program: a set-up, a run whose price comes first, and the figures.

use serde_json::{Value, json};

use super::support::{PROJECT, Pinler, Reply, Seen, StandIn};

const PROMPT: &str = "5c1d7a52-0d3c-4a7e-9d41-2f6f0f1f9c11";

/// The API of a server that knows one prompt, with its own document.
fn server(left_out: bool) -> StandIn {
    let document: Value = serde_json::from_str(include_str!(
        "../../../../contracts/openapi/pinler-api.v1.json"
    ))
    .expect("the document");
    StandIn::start(move |seen: &Seen| {
        let base = format!("/v1/projects/{PROJECT}/visibility");
        let path = seen.path.strip_prefix(&base);
        let answer = match (seen.method.as_str(), path) {
            ("GET", None) if seen.path == "/openapi.yaml" => document.clone(),
            ("POST", Some("/setup")) => json!({ "state": "working" }),
            ("GET", Some(path)) if path == format!("/prompts/{PROMPT}/run") => {
                let why = left_out.then_some("asked_soon");
                let sentence = left_out.then_some("It is asked within minutes anyway.");
                json!({
                    "promptId": PROMPT, "judgeMicros": 2_000, "leftMicros": null,
                    "totalMicros": if left_out { 0 } else { 42_000 },
                    "engines": [{ "route": "chat-app", "title": "Chat app", "priceMicros": 40_000, "leftOut": why, "sentence": sentence }],
                })
            }
            ("POST", Some(path)) if path == format!("/prompts/{PROMPT}/run") => {
                let slot = json!({ "route": "chat-app", "state": "planned", "dueAt": "2026-12-23T10:00:00Z" });
                return Some(Reply::json(
                    201,
                    &json!({ "totalMicros": 42_000, "slots": [slot] }),
                ));
            }
            ("GET", Some("/overview")) => {
                json!({ "companies": [{ "name": "Example", "own": true, "visibility": { "value": 0.41, "answers": 120 } }] })
            }
            ("GET", Some("/engines")) => json!({
                "engines": [{ "enabled": true, "offered": true, "samplesPerDay": 3, "fastMicros": 40_000, "slowMicros": 20_000 }],
                "projection": { "judgeMicros": 2_000, "monthlyMicros": 0 },
            }),
            ("POST", Some("/prompts" | "/companies")) | ("PATCH", Some(_)) => {
                json!({ "id": PROMPT })
            }
            _ => return None,
        };
        Some(Reply::json(200, &answer))
    })
}

#[test]
fn a_session_sets_up_asks_now_for_a_price_and_reads_the_figures() {
    let server = server(false);
    let pinler = Pinler::signed_in(&server.address);
    let refused = pinler.run(&["visibility", "setup", "--model", "ever.model.fake"]);
    assert_eq!(refused.code, 4, "a set-up may cost: {}", refused.all());
    let setup = pinler.run(&[
        "visibility",
        "setup",
        "--model",
        "ever.model.fake",
        "--yes",
        "--json",
    ]);
    assert_eq!(setup.code, 0, "{}", setup.all());

    let unasked = pinler.run(&["visibility", "run", PROMPT]);
    assert_eq!(unasked.code, 4, "{}", unasked.all());
    let sentence = "This asks 1 engine once and costs at most $0.042.";
    assert!(unasked.all().contains(sentence), "{}", unasked.all());
    let is_run = |seen: &Seen| seen.method == "POST" && seen.path.ends_with("/run");
    assert!(!server.seen().iter().any(is_run), "nothing ran yet");
    let ran = pinler.run(&["visibility", "run", PROMPT, "--yes", "--json"]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    assert_eq!(ran.json()["slots"][0]["state"], "planned");
    let agreed = server.seen().into_iter().find(is_run).expect("the run");
    assert_eq!(agreed.body, Some(json!({ "priceMicros": 42_000 })));

    let figures = pinler.run(&["visibility", "figures", "--days", "30", "--json"]);
    assert_eq!(figures.code, 0, "{}", figures.all());
    assert_eq!(
        figures.json()["companies"][0]["visibility"]["answers"],
        json!(120)
    );
}

#[test]
fn what_a_change_costs_a_day_is_said_before_it_happens() {
    let server = server(false);
    let pinler = Pinler::signed_in(&server.address);
    let cases: [(&[&str], &str); 3] = [
        (
            &["add-prompt", "Which booking app takes deposits?"],
            "Each engine that is on asks this prompt every day from now on. About $0.066 a day, about $1.98 a month.",
        ),
        (
            &["change-prompt", PROMPT, "--enabled", "true"],
            "About $0.066 a day, about $1.98 a month.",
        ),
        (
            &["save-company", "--name", "Cedar Salon"],
            "the judge reads each answer that has it for $0.002.",
        ),
    ];
    let changes = |server: &StandIn| {
        let seen = server.seen();
        seen.iter().filter(|one| one.method != "GET").count()
    };
    for (count, (typed, sentence)) in cases.into_iter().enumerate() {
        let command = [&["visibility"][..], typed].concat();
        let asked = pinler.run(&command);
        assert_eq!(asked.code, 4, "{typed:?}: {}", asked.all());
        assert!(asked.all().contains(sentence), "{typed:?}: {}", asked.all());
        assert!(asked.all().contains("--yes"), "{}", asked.all());
        assert_eq!(changes(&server), count, "nothing changed yet");
        let agreed = pinler.run(&[&command[..], &["--yes"]].concat());
        assert_eq!(agreed.code, 0, "{typed:?}: {}", agreed.all());
        assert_eq!(changes(&server), count + 1);
    }
    let tagged = ["visibility", "change-prompt", PROMPT, "--tags", "deposits"];
    let tagged = pinler.run(&tagged);
    assert_eq!(tagged.code, 0, "a tag costs nothing: {}", tagged.all());
}

#[test]
fn a_brand_that_a_model_begins_to_read_is_asked_about() {
    let document: Value = serde_json::from_str(include_str!(
        "../../../../contracts/openapi/pinler-api.v1.json"
    ))
    .expect("the document");
    let server = StandIn::start(move |seen: &Seen| {
        let answer = match (seen.method.as_str(), seen.path.as_str()) {
            ("GET", "/openapi.yaml") => document.clone(),
            // The brand is read for its names alone, so the judge adds nothing yet.
            ("GET", path) if path.ends_with("/engines") => {
                json!({ "engines": [], "projection": { "judgeMicros": 0, "monthlyMicros": 0 } })
            }
            ("PUT", _) => json!({ "judgeMode": "model" }),
            _ => return None,
        };
        Some(Reply::json(200, &answer))
    });
    let pinler = Pinler::signed_in(&server.address);
    let brand = ["visibility", "save-brand", "--name", "Example", "--website"];
    let brand = [&brand[..], &["example.com"]].concat();
    let asked = pinler.run(&brand);
    assert_eq!(asked.code, 4, "a model reads from now on: {}", asked.all());
    let sentence = "the judge may cost money";
    assert!(asked.all().contains(sentence), "{}", asked.all());
    assert!(
        !server.seen().iter().any(|seen| seen.method == "PUT"),
        "nothing was saved"
    );
    let by_names = pinler.run(&[&brand[..], &["--judge-mode", "names"]].concat());
    assert_eq!(by_names.code, 0, "names cost nothing: {}", by_names.all());
}

#[test]
fn a_price_that_cannot_be_read_is_not_shown_as_nothing() {
    let document: Value = serde_json::from_str(include_str!(
        "../../../../contracts/openapi/pinler-api.v1.json"
    ))
    .expect("the document");
    let server = StandIn::start(move |seen: &Seen| {
        (seen.path == "/openapi.yaml").then(|| Reply::json(200, &document))
    });
    let pinler = Pinler::signed_in(&server.address);
    let asked = pinler.run(&[
        "visibility",
        "add-prompt",
        "Which booking app takes deposits?",
    ]);
    assert_eq!(asked.code, 4, "{}", asked.all());
    assert!(
        asked.all().contains("each answer costs money"),
        "{}",
        asked.all()
    );
    assert!(!asked.all().contains('$'), "{}", asked.all());
}

#[test]
fn a_run_that_can_ask_no_engine_says_why() {
    let server = server(true);
    let pinler = Pinler::signed_in(&server.address);
    let ran = pinler.run(&["visibility", "run", PROMPT, "--yes"]);
    assert_eq!(ran.code, 4, "{}", ran.all());
    let why = "Chat app: It is asked within minutes anyway.";
    assert!(ran.all().contains(why), "{}", ran.all());
    assert!(server.seen().iter().all(|seen| seen.method != "POST"));
}
