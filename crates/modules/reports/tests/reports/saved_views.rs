// SPDX-License-Identifier: Apache-2.0
//! The four routes of the saved views answer what the old ones answered, call by call, over the same project and audits.

use axum::http::StatusCode;
use ever_pinler_audits_api::{CompletedAudit, ProjectId};
use ever_pinler_core::moment;
use ever_pinler_test_utils::{CountedIds, two_workspaces};
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::names::Names;
use crate::support::{Answer, Running, start};
use crate::world::{GAPS, QUIET};

const RECORDED: &str = include_str!("../../../../../tests/golden/api/saved-views.jsonl");

/// The audits of the old test, by the names its recording gives them.
const AUDITS: [(&str, u64); 6] = [
    ("<id:5>", 5),
    ("<id:6>", 6),
    ("<id:8>", 8),
    ("<id:9>", 9),
    ("<id:10>", 10),
    ("<id:11>", 11),
];

fn day(text: &str) -> OffsetDateTime {
    let at = json!(format!("{text}T00:00:00Z"));
    moment::deserialize(at).expect("a day")
}

/// The audits of the old test: two of the project with one scope, one of another workspace, one of another project, and
/// two of the project with other scopes.
fn add_audits(running: &Running) {
    let [acme, birch] = two_workspaces();
    let add = |workspace, project: Uuid, (id, at): (u64, &str), scope: &str| {
        let audit = CompletedAudit {
            id: CountedIds::nth(id),
            created_at: day(at),
            scope: scope.to_owned(),
        };
        running.audits.add(workspace, ProjectId(project), audit);
    };
    add(acme.id, GAPS, (5, "2025-01-01"), "the shop");
    add(acme.id, GAPS, (6, "2025-02-01"), "the shop");
    add(birch.id, FOREIGN, (8, "2025-03-01"), "the shop");
    add(acme.id, QUIET, (9, "2025-02-02"), "the shop");
    add(acme.id, GAPS, (10, "2025-03-10"), "another series");
    add(acme.id, GAPS, (11, "2025-03-10"), "another start");
}

/// A project of the other workspace, which no route here is asked for.
const FOREIGN: Uuid = Uuid::from_u128(0xF0);

/// The names of the first recorded server: the projects and the audits, which this test knows before it asks.
fn first_names() -> Names {
    let mut names = Names::default();
    names.give("<id:1>", GAPS.to_string());
    names.give("<id:2>", QUIET.to_string());
    for (name, id) in AUDITS {
        names.give(name, CountedIds::nth(id).to_string());
    }
    names
}

/// The names of the server after its restart, which counts from the start again.
fn names_after_restart(before: &Names) -> Names {
    let mut names = Names::default();
    for (new, old) in [
        ("<id:1>", "<id:1>"),
        ("<id:2>", "<id:4>"),
        ("<id:3>", "<id:7>"),
    ] {
        names.give(new, before.here(old));
    }
    names
}

/// Asks a recorded call as the workspace of its key.
async fn ask(running: &Running, names: &Names, call: &Value) -> Answer {
    let asked = &call["request"];
    let path = names.here(asked["path"].as_str().expect("a path"));
    let path = match asked["query"].as_str() {
        Some(query) => format!("{path}?{query}"),
        None => path,
    };
    let is_first = asked["headers"]["authorization"] == "Bearer <key:a>";
    let tenant = if is_first { "alpha" } else { "beta" };
    let method = asked["method"].as_str().expect("a method");
    let body = asked["body"]["json"].as_object();
    let body = body.map(|body| names.here(&json!(body).to_string()));
    let key = asked["headers"]["idempotency-key"].as_str();
    running.send(tenant, method, &path, body, key).await
}

#[tokio::test]
async fn the_routes_answer_every_recorded_call() {
    let running = start(&[]).await;
    add_audits(&running);
    let mut names = first_names();
    let mut server = 1;
    let mut compared = 0;
    for (place, line) in RECORDED.lines().enumerate() {
        let call: Value = serde_json::from_str(line).expect("a recorded call");
        let asked = &call["request"];
        // The projects are there already, and no route takes a view away: the router says so for every module.
        if asked["path"] == "/v1/projects" || asked["method"] == "DELETE" {
            continue;
        }
        if call["server"] != server {
            server = 2;
            names = names_after_restart(&names);
        }
        running.clock.advance(Duration::seconds(1));
        let answer = ask(&running, &names, &call).await;
        let old = &call["answer"];
        assert_eq!(
            answer.status.as_u16(),
            old["status"],
            "{place}: {}",
            answer.body
        );
        let old = &old["body"]["json"];
        if answer.status.is_success() {
            names.compare(&answer.body, old, &place.to_string());
        } else if old["message"].is_string() {
            assert_eq!(answer.body["message"], old["message"], "{place}");
        }
        compared += 1;
    }
    assert_eq!(compared, 32);
}

async fn save(running: &Running, body: &Value, key: Option<&str>) -> Answer {
    let path = format!("/v1/projects/{GAPS}/saved-views");
    running
        .send("alpha", "POST", &path, Some(body.to_string()), key)
        .await
}

fn winter() -> Value {
    let filters = json!({
        "baselineFrom": "2025-01-01", "baselineTo": "2025-01-31",
        "currentFrom": "2025-02-01", "currentTo": "2025-02-28",
    });
    json!({ "name": "Winter", "report": "answer-cohorts", "filters": filters })
}

#[tokio::test]
async fn filters_that_are_no_object_are_refused_in_one_sentence() {
    let running = start(&[]).await;
    for filters in [json!("2025-01-01"), json!([])] {
        let mut body = winter();
        body["filters"] = filters;
        let answer = save(&running, &body, None).await;
        assert_eq!(
            (answer.status, &answer.body["message"]),
            (StatusCode::BAD_REQUEST, &json!("filters must be an object"))
        );
    }
}

/// Two requests with one key at the same moment keep one view, and two changes of one revision keep one change.
#[tokio::test]
async fn what_two_people_do_at_once_happens_once() {
    let running = start(&[]).await;
    let body = winter();
    let (one, two) = tokio::join!(
        save(&running, &body, Some("winter")),
        save(&running, &body, Some("winter"))
    );
    assert_eq!(
        (one.status, two.status),
        (StatusCode::CREATED, StatusCode::CREATED)
    );
    assert_eq!(one.body, two.body);
    let path = format!("/v1/projects/{GAPS}/saved-views");
    let all = running.get(Some("alpha"), &path).await;
    assert_eq!(all.body["items"].as_array().map(Vec::len), Some(1));

    let view = format!("{path}/{}", one.body["id"].as_str().expect("an id"));
    let change = |name: &str| Some(json!({ "revision": 1, "name": name }).to_string());
    let (one, two) = tokio::join!(
        running.send("alpha", "PATCH", &view, change("First"), None),
        running.send("alpha", "PATCH", &view, change("Second"), None)
    );
    let mut both = [one.status, two.status];
    both.sort();
    assert_eq!(both, [StatusCode::OK, StatusCode::CONFLICT]);
    let kept = running.get(Some("alpha"), &view).await;
    assert_eq!(kept.body["revision"], 2);
}

async fn patch(running: &Running, view: &str, change: &Value) -> Answer {
    running
        .send("alpha", "PATCH", view, Some(change.to_string()), None)
        .await
}

/// A view outlives the audits it selects: it opens with those that are left, and takes a new name, the archive and other
/// filters. Only filters that ask for an audit that is gone are refused.
#[tokio::test]
async fn a_view_of_an_audit_that_is_gone_can_still_be_opened_and_changed() {
    let running = start(&[]).await;
    add_audits(&running);
    let (kept, gone) = (CountedIds::nth(5), CountedIds::nth(6));
    let filters = json!({ "baselineId": kept, "currentId": gone });
    let body = json!({ "name": "Shop", "report": "audit-history", "filters": filters });
    let saved = save(&running, &body, None).await;
    let selections = &saved.body["selections"];
    assert_eq!(selections["current"]["id"], json!(gone), "{}", saved.body);
    let baseline = json!({ "baseline": selections["baseline"] });
    let path = format!(
        "/v1/projects/{GAPS}/saved-views/{}",
        saved.body["id"].as_str().expect("an id")
    );
    running.audits.clear();
    let [acme, _] = two_workspaces();
    let left = CompletedAudit {
        id: kept,
        created_at: day("2025-01-01"),
        scope: "the shop".to_owned(),
    };
    running.audits.add(acme.id, ProjectId(GAPS), left);

    let opened = running.get(Some("alpha"), &path).await;
    assert_eq!(opened.status, StatusCode::OK, "{}", opened.body);
    assert_eq!(
        (&opened.body["filters"], &opened.body["selections"]),
        (&filters, &baseline)
    );
    let changes = [
        json!({ "revision": 1, "name": "Shop pages" }),
        json!({ "revision": 2, "archived": true }),
        json!({ "revision": 3, "archived": false }),
    ];
    for change in changes {
        let answer = patch(&running, &path, &change).await;
        assert_eq!(answer.status, StatusCode::OK, "{change}: {}", answer.body);
        assert_eq!(
            (&answer.body["filters"], &answer.body["selections"]),
            (&filters, &baseline),
            "{change}"
        );
    }

    let refused = patch(
        &running,
        &path,
        &json!({ "revision": 4, "filters": filters }),
    )
    .await;
    let sentence = "Selected audit unavailable for this project.";
    assert_eq!(
        (refused.status, &refused.body["message"]),
        (StatusCode::NOT_FOUND, &json!(sentence))
    );
    let answer = patch(&running, &path, &json!({ "revision": 4, "filters": {} })).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    assert_eq!(
        (
            &answer.body["name"],
            &answer.body["filters"],
            &answer.body["selections"]
        ),
        (&json!("Shop pages"), &json!({}), &json!({}))
    );
    let empty = patch(&running, &path, &json!({ "revision": 5 })).await;
    assert_eq!(
        (empty.status, &empty.body["message"]),
        (
            StatusCode::BAD_REQUEST,
            &json!("Choose a saved view change.")
        )
    );
}
