// SPDX-License-Identifier: Apache-2.0
//! Modules and plugins are listed and switched.

use axum::http::StatusCode;
use ever_pinler_core::name::PartId;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::ROLES;
use ever_pinler_test_utils::two_workspaces;
use serde_json::{Value, json};

use crate::support::{start, start_as};

#[tokio::test]
async fn the_modules_are_listed_with_why_one_stays_on() {
    let running = start().await;
    let modules = running.done("owner acme", "GET modules", None).await;
    let platform = json!({
        "id": "platform",
        "title": "Modules and plugins",
        "summary": "Shows what runs here and lets you switch it on and off.",
        "version": "0.1.0",
        "phase": "stable",
        "on": true,
        "lock": { "reason": "always_on", "sentence": "Modules and plugins is always on." },
    });
    let notes = json!({
        "id": "notes",
        "title": "Notes",
        "summary": "It.",
        "version": "0.1.0",
        "phase": "stable",
        "on": true,
        "lock": {
            "reason": "needed_by",
            "sentence": "Notes stays on, because Reports needs it.",
        },
    });
    let reports = json!({
        "id": "reports",
        "title": "Reports",
        "summary": "It.",
        "version": "0.1.0",
        "phase": "stable",
        "on": true,
        "lock": null,
    });
    let found = modules.as_array().expect("a list");
    assert_eq!(found.len(), 3);
    for module in [platform, notes, reports] {
        assert!(found.contains(&module), "{module} is not in {modules}");
    }
}

#[tokio::test]
async fn an_owner_switches_a_module_and_the_others_learn_of_it() {
    for role in ROLES {
        let running = start_as(role, false).await;
        let path = "PATCH modules/reports";
        let off = Some(json!({ "on": false }));
        let answer = running.done("owner acme", path, off.clone()).await;
        assert_eq!(answer["id"], "reports");
        assert_eq!(answer["on"], false);

        let reports = PartId::parse("reports").expect("an id");
        let is_on = async |workspace: usize| {
            let scope = TenantScope::for_workspace(two_workspaces()[workspace].id);
            let answer = running.host.is_on(&scope, &reports).await;
            answer.expect("an answer")
        };
        assert!(!is_on(0).await);
        assert!(is_on(1).await, "the other workspace keeps it");
        let theirs = running.one("owner birch", "modules", "reports").await;
        assert_eq!(theirs["on"], true);

        let data = json!({ "module": "reports", "on": false });
        let events = running.rows("host_events", "id").await;
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["event_type"], "platform.module.switched.v1");
        assert_eq!(events[0]["data"], data);
        let entries = running.rows("host_audit", "id").await;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0]["entry_type"], "platform.module.switched");
        assert_eq!(entries[0]["actor"], "account");
        assert_eq!(entries[0]["details"], data);

        running.done("owner acme", path, off).await;
        let events = running.rows("host_events", "id").await;
        assert_eq!(events.len(), 1, "nothing changed the second time");
        let on = Some(json!({ "on": true }));
        let answer = running.done("owner acme", path, on).await;
        assert_eq!(answer["on"], true);
        assert!(is_on(0).await);
        assert_eq!(running.rows("host_audit", "id").await.len(), 2);
    }
}

#[tokio::test]
async fn a_plugin_is_switched_the_same_way() {
    let running = start().await;
    let off = Some(json!({ "on": false }));
    let path = "PATCH plugins/example.search";
    let answer = running.done("owner acme", path, off).await;
    assert_eq!(answer["on"], false);
    let theirs = running
        .one("owner birch", "plugins", "example.search")
        .await;
    assert_eq!(theirs["on"], true);
    let data = json!({ "plugin": "example.search", "change": "switched_off" });
    let events = running.rows("host_events", "id").await;
    assert_eq!(events[0]["event_type"], "platform.plugin.configured.v1");
    assert_eq!(events[0]["data"], data);
    let entries = running.rows("host_audit", "id").await;
    assert_eq!(entries[0]["details"], data);
}

#[tokio::test]
async fn what_must_stay_on_is_refused_with_its_sentence() {
    let running = start().await;
    for (path, sentence) in [
        ("modules/platform", "Modules and plugins is always on."),
        ("modules/notes", "Notes stays on, because Reports needs it."),
        (
            "plugins/example.mail",
            "Example Mail was chosen by the operator for everybody here.",
        ),
    ] {
        let off = Some(json!({ "on": false }));
        let request = format!("PATCH {path}");
        let (status, problem) = running.send("owner acme", &request, off).await;
        assert_eq!(status, StatusCode::CONFLICT);
        let expected = json!({ "status": 409, "code": "always_on", "message": sentence });
        assert_eq!(problem, expected);
        let on = Some(json!({ "on": true }));
        running.done("owner acme", &request, on).await;
    }
    let events = running.rows("host_events", "id").await;
    assert_eq!(events, Vec::<Value>::new());
}

#[tokio::test]
async fn an_id_finds_a_part_of_its_own_kind_only() {
    let running = start().await;
    for (request, body) in [
        ("PATCH modules/example.search", json!({ "on": false })),
        ("PATCH modules/nothing", json!({ "on": false })),
        ("PATCH modules/No%20Id", json!({ "on": false })),
        ("PATCH plugins/reports", json!({ "on": false })),
        ("PUT plugins/reports/settings", json!({ "settings": {} })),
        ("PATCH plugins/nothing/account", json!({ "fields": {} })),
    ] {
        let (status, problem) = running.send("owner acme", request, Some(body)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{request}");
        let sentence = "There is no such module or plugin here.";
        assert_eq!(problem["message"], sentence);
    }
    let request = "DELETE plugins/reports/account";
    let (status, _) = running.send("owner acme", request, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
