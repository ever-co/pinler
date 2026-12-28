// SPDX-License-Identifier: Apache-2.0
//! The rules as somebody meets them: while they write, with a saved version, and when they approve.

use super::approval::{approve_at, read, yes_to};
use super::texts::{path_of, save, saved_versions, words};
use super::*;

fn with_a_gap() -> Value {
    let mut words = words("Hello [Name]");
    words["blocks"] = json!([{ "content": {
        "kind": "button",
        "line": [{ "kind": "words", "text": "Book" }],
        "to": { "kind": "address", "address": "https://slotwise.test" },
    } }]);
    words
}

fn codes(checks: &Value) -> Vec<&str> {
    let findings = checks["findings"].as_array().expect("findings");
    findings
        .iter()
        .map(|finding| finding["code"].as_str().expect("a code"))
        .collect()
}

#[tokio::test]
async fn a_draft_is_checked_and_so_are_words_that_are_not_saved() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let german = path_of(&template, "de");
    let path = format!("{german}/check");
    let empty = bench.done(Method::POST, &path, None).await;
    assert_eq!(codes(&empty)[..2], ["no-subject", "no-text"]);
    assert_eq!(empty["holds"], true);

    bench
        .done(Method::PUT, &german, save(1, &with_a_gap()))
        .await;
    let draft = bench.done(Method::POST, &path, None).await;
    let finding = json!({
        "code": "left-over",
        "holds": true,
        "message": "This looks left over: [Name]",
        "place": "subject",
    });
    assert_eq!(draft["findings"][0], finding);
    assert_eq!(draft["rulesDated"], "2026-12-23");
    let sentence = "Reading ease is not measured in this language.";
    assert_eq!(draft["notMeasured"], json!([sentence]));

    let words = json!({ "words": words("Hello") });
    let unsaved = bench.done(Method::POST, &path, Some(words.clone())).await;
    assert_eq!(
        (&unsaved["holds"], codes(&unsaved).contains(&"left-over")),
        (&json!(false), false)
    );
    let french = format!("{}/check", path_of(&template, "fr"));
    assert_eq!(
        bench.done(Method::POST, &french, Some(words)).await["holds"],
        false
    );
    let refusal = bench.refusal(Method::POST, &french, None).await;
    assert_eq!(refusal.0, 404, "there is no text in French");
    let kept = bench.done(Method::GET, &german, None).await;
    assert_eq!(kept["draft"]["revision"], 2, "a check changes nothing");
}

#[tokio::test]
async fn what_the_rules_found_is_kept_with_a_version() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let german = path_of(&template, "de");
    bench
        .done(Method::PUT, &german, save(1, &with_a_gap()))
        .await;
    let path = format!("/{}/versions", id_of(&template));
    let saved = bench.done(Method::POST, &path, None).await;
    let version = &saved["versions"][0]["id"].as_str().expect("an id");
    let shown = bench
        .done(Method::GET, &format!("{path}/{version}"), None)
        .await;
    assert_eq!(codes(&shown["checks"])[0], "left-over");
    let [row] = &saved_versions(&bench, &template).await[..] else {
        unreachable!("one version");
    };
    assert_eq!(
        row.rules_dated.map(|day| day.to_string()).as_deref(),
        Some("2026-12-23")
    );
    let mail = "[Name]".to_owned();
    assert!(
        row.findings
            .as_ref()
            .is_some_and(|kept| kept.to_string().contains(&mail))
    );
}

#[tokio::test]
async fn something_that_holds_keeps_a_version_from_being_approved() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let german = path_of(&template, "de");
    bench
        .done(Method::PUT, &german, save(1, &with_a_gap()))
        .await;
    let path = format!("/{}/versions", id_of(&template));
    bench.done(Method::POST, &path, None).await;
    let reading = read(&bench, &template).await;
    let waits = &reading["versions"][0];
    assert_eq!(waits["checks"]["holds"], true);

    let approve = approve_at(&template);
    let writer = &bench.writer;
    let (status, refusal) = bench
        .call(writer, Method::POST, &approve, Some(yes_to(&reading)))
        .await;
    assert_eq!(
        (status.as_u16(), &refusal["code"]),
        (409, &json!("checks_open"))
    );
    assert_eq!(
        refusal["message"],
        "Fix these first: This looks left over: [Name]"
    );
    let finding = json!({
        "versionId": waits["version"]["id"],
        "language": "de",
        "code": "left-over",
        "message": "This looks left over: [Name]",
        "place": "subject",
    });
    assert_eq!(refusal["findings"], json!([finding]));

    bench
        .done(Method::PUT, &german, save(2, &words("Hello")))
        .await;
    bench.done(Method::POST, &path, None).await;
    let reading = read(&bench, &template).await;
    assert_eq!(reading["versions"][0]["checks"]["holds"], false);
    assert_ne!(
        codes(&reading["versions"][0]["checks"]),
        Vec::<&str>::new(),
        "there is advice"
    );
    bench
        .done(Method::POST, &approve, Some(yes_to(&reading)))
        .await;
}
