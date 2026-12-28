// SPDX-License-Identifier: Apache-2.0
//! Settings and accounts are saved, checked and removed, and a secret never comes back.

use axum::http::StatusCode;
use ever_pinler_db::testing::ROLES;
use serde_json::{Value, json};
use time::Duration;

use crate::support::{RIGHT_KEY, Running, SILENT_KEY, WRONG_KEY, start, start_as};

const OWNER: &str = "owner acme";
const SITE: &str = "https://search.example.com";
const ACCOUNT: &str = "PATCH plugins/example.search/account";
const SETTINGS: &str = "PUT plugins/example.search/settings";

fn account(token: &str) -> Value {
    json!({ "fields": { "site": SITE, "token": token } })
}

async fn search(running: &Running) -> Value {
    running.one(OWNER, "plugins", "example.search").await
}

#[tokio::test]
async fn a_plugin_is_listed_with_its_forms() {
    let running = start().await;
    let form = json!([
        {
            "name": "results",
            "label": "Results to read",
            "type": "number",
            "required": false,
            "minimum": 10.0,
            "maximum": 100.0,
            "whole": true,
        },
        {
            "name": "depth",
            "label": "How deep",
            "type": "select",
            "required": false,
            "choices": [
                { "value": "first", "label": "First page" },
                { "value": "all", "label": "All pages" },
            ],
        },
    ]);
    let site = "Address of the service";
    let account_form = json!({
        "fields": [
            { "name": "site", "label": site, "secret": false, "required": true },
            { "name": "token", "label": "Access token", "secret": true, "required": true },
        ],
        "anyOf": [],
    });
    let expected = json!({
        "id": "example.search",
        "title": "Example Search",
        "summary": "Reads public search results.",
        "version": "0.1.0",
        "phase": "stable",
        "on": true,
        "lock": null,
        "fake": false,
        "configured": false,
        "settingsForm": form,
        "settings": { "results": 20, "depth": "first" },
        "accountForm": account_form,
        "account": null,
        "moreAccounts": [],
        "usesOperatorsAccount": false,
        "check": null,
    });
    assert_eq!(search(&running).await, expected);
    let mail = running.one(OWNER, "plugins", "example.mail").await;
    assert_eq!(mail["fake"], true);
    assert_eq!(mail["accountForm"], Value::Null);
    assert_eq!(mail["settingsForm"], json!([]));
    assert_eq!(mail["lock"]["reason"], "chosen_by_operator");
}

#[tokio::test]
async fn settings_are_kept_and_a_missing_one_goes_back_to_its_default() {
    for role in ROLES {
        let running = start_as(role, false).await;
        let all = Some(json!({ "settings": { "results": 50, "depth": "all" } }));
        let answer = running.done(OWNER, SETTINGS, all).await;
        let saved = json!({ "results": 50, "depth": "all" });
        assert_eq!(answer["settings"], saved);
        let one = Some(json!({ "settings": { "depth": "all" } }));
        let answer = running.done(OWNER, SETTINGS, one).await;
        let saved = json!({ "results": 20, "depth": "all" });
        assert_eq!(answer["settings"], saved);

        let entries = running.rows("host_audit", "id").await;
        let names = entries.iter().map(|entry| &entry["details"]["fields"]);
        let names: Vec<&Value> = names.collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&&json!(["depth", "results"])), "{names:?}");
        assert!(names.contains(&&json!(["depth"])), "{names:?}");
        let theirs = running
            .one("owner birch", "plugins", "example.search")
            .await;
        let untouched = json!({ "results": 20, "depth": "first" });
        assert_eq!(theirs["settings"], untouched);
    }
}

#[tokio::test]
async fn every_wrong_value_is_named_and_nothing_is_saved() {
    let running = start().await;
    let wrong = json!({ "settings": { "results": 5, "depth": "deep", "other": 1 } });
    let (status, problem) = running.send(OWNER, SETTINGS, Some(wrong)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let sentence = "Some values are not right. Correct them and save again.";
    assert_eq!(problem["message"], sentence);
    let errors = json!([
        { "path": "results", "message": "It must be 10 or more." },
        { "path": "depth", "message": "It must be one of the choices." },
        { "path": "other", "message": "There is no such setting." },
    ]);
    assert_eq!(problem["errors"], errors);

    let wrong = json!({ "fields": { "token": " ", "name": "x" } });
    let (status, problem) = running.send(OWNER, ACCOUNT, Some(wrong)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(problem["errors"].as_array().expect("errors").len(), 2);
    let mail = "PATCH plugins/example.mail/account";
    let (status, problem) = running.send(OWNER, mail, Some(account(RIGHT_KEY))).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(problem["code"], "takes_no_account");
    for table in ["host_events", "host_audit", "host_jobs"] {
        let rows = running.rows(table, "id").await;
        assert_eq!(rows, Vec::<Value>::new(), "{table}");
    }
}

#[tokio::test]
async fn an_account_is_saved_checked_and_removed() {
    for role in ROLES {
        let running = start_as(role, false).await;
        let saved = running.done(OWNER, ACCOUNT, Some(account(RIGHT_KEY))).await;
        assert_eq!(saved["configured"], true);
        assert_eq!(saved["account"]["filled"], json!(["site", "token"]));
        assert_eq!(saved["account"]["shown"], json!({ "site": SITE }));
        assert_eq!(saved["account"]["savedAt"], "2026-03-02T09:00:00Z");
        let waiting = json!({ "state": "waiting", "message": null });
        assert_eq!(saved["check"], waiting);

        assert_eq!(running.work().await, 1);
        let note = "The account of Example Ltd.";
        let passed = json!({ "state": "passed", "message": note });
        assert_eq!(search(&running).await["check"], passed);

        let emptied = Some(json!({ "fields": { "token": null } }));
        let saved = running.done(OWNER, ACCOUNT, emptied).await;
        assert_eq!(saved["account"]["filled"], json!(["site"]));
        assert_eq!(saved["configured"], false);
        running.work().await;
        let check = &search(&running).await["check"];
        assert_eq!(*check, Value::Null, "half an account is not checked");

        let remove = "DELETE plugins/example.search/account";
        let left = running.done(OWNER, remove, None).await;
        assert_eq!(left["account"], Value::Null);
        running.done(OWNER, remove, None).await;
        let events = running.rows("host_events", "id").await;
        let changes = events.iter().map(|event| &event["data"]["change"]);
        let changes: Vec<&Value> = changes.collect();
        assert_eq!(changes.len(), 3, "{changes:?}");
        assert!(changes.contains(&&json!("account_removed")), "{changes:?}");
    }
}

#[tokio::test]
async fn a_key_the_service_refuses_is_not_repeated() {
    let running = start().await;
    running.done(OWNER, ACCOUNT, Some(account(WRONG_KEY))).await;
    running.work().await;
    let sentence = "The service refused what was saved.";
    let refused = json!({ "state": "failed", "message": sentence });
    assert_eq!(search(&running).await["check"], refused);
}

#[tokio::test]
async fn a_service_that_does_not_answer_is_given_up_and_the_page_says_so() {
    let running = start().await;
    running
        .done(OWNER, ACCOUNT, Some(account(SILENT_KEY)))
        .await;
    for seconds in [5, 20] {
        assert_eq!(running.work().await, 1);
        assert_eq!(search(&running).await["check"]["state"], "waiting");
        running.later(Duration::seconds(seconds + 1));
    }
    assert_eq!(running.work().await, 1);
    let check = search(&running).await["check"].clone();
    assert_eq!(check["state"], "failed");
    let sentence = check["message"].as_str().expect("a sentence");
    assert!(sentence.contains("Save again"), "{sentence}");
}

#[tokio::test]
async fn a_late_answer_about_an_older_change_is_left_out() {
    let running = start().await;
    running
        .done(OWNER, ACCOUNT, Some(account(SILENT_KEY)))
        .await;
    assert_eq!(running.work().await, 1);
    running.done(OWNER, ACCOUNT, Some(account(RIGHT_KEY))).await;
    assert_eq!(running.work().await, 1);
    assert_eq!(search(&running).await["check"]["state"], "passed");
    running.later(Duration::minutes(1));
    assert_eq!(running.work().await, 1);
    assert_eq!(search(&running).await["check"]["state"], "passed");
}

#[tokio::test]
async fn a_secret_goes_in_and_never_comes_out() {
    let running = start().await;
    let mut seen = Vec::new();
    for key in [RIGHT_KEY, WRONG_KEY, SILENT_KEY] {
        seen.push(running.done(OWNER, ACCOUNT, Some(account(key))).await);
        running.work().await;
        for list in ["GET plugins", "GET modules", "GET tools", "GET me"] {
            seen.push(running.done(OWNER, list, None).await);
        }
    }
    let unknown = json!({ "fields": { "token": RIGHT_KEY, "other": WRONG_KEY } });
    seen.push(running.send(OWNER, ACCOUNT, Some(unknown)).await.1);
    let a_list = json!({ "fields": { "token": [RIGHT_KEY] } });
    seen.push(running.send(OWNER, ACCOUNT, Some(a_list)).await.1);
    for (table, order) in [
        ("host_parts", "part"),
        ("host_jobs", "id"),
        ("host_events", "id"),
        ("host_audit", "id"),
        ("platform_settings_checks", "id"),
    ] {
        let rows = running.rows(table, order).await;
        assert!(!rows.is_empty(), "{table}");
        seen.extend(rows);
    }
    for text in seen.iter().map(Value::to_string) {
        for key in [RIGHT_KEY, WRONG_KEY, SILENT_KEY] {
            assert!(!text.contains(key), "{text}");
        }
    }
}

#[tokio::test]
async fn more_accounts_are_added_renamed_and_removed_and_their_secrets_never_come_out() {
    let running = start().await;
    let add = "POST plugins/example.search/accounts";
    let shop = json!({ "label": " Shop ", "fields": { "site": SITE, "token": RIGHT_KEY } });
    let answer = running.done(OWNER, add, Some(shop)).await;
    assert_eq!(
        answer["account"],
        Value::Null,
        "the first account stays as it was"
    );
    let more = &answer["moreAccounts"][0];
    assert_eq!(more["label"], "Shop");
    assert_eq!(more["account"]["filled"], json!(["site", "token"]));
    assert_eq!(more["account"]["shown"], json!({ "site": SITE }));
    let id = more["id"].as_str().expect("an id").to_owned();
    let theirs = running
        .one("owner birch", "plugins", "example.search")
        .await;
    assert_eq!(theirs["moreAccounts"], json!([]), "another workspace");

    let unnamed = json!({ "label": " ", "fields": { "token": WRONG_KEY } });
    let (status, problem) = running.send(OWNER, add, Some(unnamed)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        problem["errors"],
        json!([{ "path": "label", "message": "It must be filled in." }])
    );

    let rename = format!("PATCH plugins/example.search/accounts/{id}");
    let blog = Some(json!({ "label": "Blog", "fields": { "token": SILENT_KEY } }));
    let renamed = running.done(OWNER, &rename, blog).await;
    assert_eq!(renamed["moreAccounts"][0]["label"], "Blog");
    assert_eq!(
        renamed["moreAccounts"][0]["account"]["shown"],
        json!({ "site": SITE })
    );
    let nowhere = "PATCH plugins/example.search/accounts/00000000-0000-4000-8000-000000000009";
    let (status, _) = running
        .send(OWNER, nowhere, Some(json!({ "label": "X", "fields": {} })))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let remove = format!("DELETE plugins/example.search/accounts/{id}");
    let left = running.done(OWNER, &remove, None).await;
    assert_eq!(left["moreAccounts"], json!([]));
    running.done(OWNER, &remove, None).await;
    let audit = running.rows("host_audit", "id").await;
    let named = audit
        .iter()
        .filter(|entry| entry["details"]["account"] == json!(id));
    assert_eq!(
        named.count(),
        3,
        "added, saved again and removed: {audit:?}"
    );
    let mut seen = vec![answer, renamed, left];
    seen.extend(audit);
    seen.extend(running.rows("host_events", "id").await);
    for text in seen.iter().map(Value::to_string) {
        for key in [RIGHT_KEY, WRONG_KEY, SILENT_KEY] {
            assert!(!text.contains(key), "{text}");
        }
    }
}
