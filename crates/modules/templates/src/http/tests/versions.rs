// SPDX-License-Identifier: Apache-2.0
//! Saved versions: one for each text and no more, never changed, listed with who approved them, and taken up again.

use std::collections::BTreeSet;

use futures_util::future::join_all;

use super::texts::{path_of, save, saved_versions, words};
use super::*;
use crate::versions::MOST_VERSIONS;

async fn save_version(bench: &Bench, template: &Value) -> Value {
    let path = format!("/{}/versions", id_of(template));
    let saved = bench.done(Method::POST, &path, None).await;
    saved["versions"][0].clone()
}

#[tokio::test]
async fn the_same_text_is_one_version_and_another_text_the_next() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let path = path_of(&template, "de");
    bench
        .done(Method::PUT, &path, save(1, &words("Hello")))
        .await;
    let first = save_version(&bench, &template).await;
    let expected = json!({
        "id": first["id"],
        "language": "de",
        "number": 1,
        "state": "not-approved",
        "inUse": false,
        "approval": null,
        "fields": [],
        "savedBy": { "kind": "person", "name": "Maria" },
        "savedAt": NOW,
    });
    assert_eq!(first, expected);
    assert_eq!(save_version(&bench, &template).await, first);

    bench
        .done(Method::PUT, &path, save(2, &words("Hello!")))
        .await;
    let second = save_version(&bench, &template).await;
    assert_eq!(second["number"], 2);
    let one = format!("/{}/versions/{}", id_of(&template), id_of(&first));
    let kept = bench.done(Method::GET, &one, None).await;
    assert_eq!(kept["words"], words("Hello"), "a version never changes");
    assert_eq!(kept["version"], first);

    bench
        .done(Method::PUT, &path, save(3, &words("Hello")))
        .await;
    let third = save_version(&bench, &template).await;
    assert_eq!(third["number"], 3, "only the newest one is taken again");
}

/// Everything a reader gets has a part in the mark.
#[tokio::test]
async fn one_changed_thing_gives_another_mark() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let path = path_of(&template, "de");
    let line = |link: Value| json!([{ "kind": "words", "text": "Hi", "link": link }]);
    let page = |address: &str| json!({ "kind": "address", "address": address });
    let text = |line: Value| json!({ "content": { "kind": "text", "line": line } });
    let picture = |id: u128| {
        let id = Uuid::from_u128(id);
        json!({ "content": { "kind": "picture", "picture": id, "words": "" } })
    };
    let plain = words("Hello");
    let mut other_preview = plain.clone();
    other_preview["preview"] = json!([{ "kind": "words", "text": "Soon" }]);
    let with = |block: Value| {
        let mut words = plain.clone();
        words["blocks"] = json!([block]);
        words
    };
    let texts = [
        plain.clone(),
        words("Hello "),
        other_preview,
        with(text(line(page("https://slotwise.example.com/a")))),
        with(text(line(page("https://slotwise.example.com/b")))),
        with(picture(1)),
        with(picture(2)),
    ];
    for (revision, words) in (1..).zip(&texts) {
        bench.done(Method::PUT, &path, save(revision, words)).await;
        save_version(&bench, &template).await;
    }
    let english = path_of(&template, "en");
    bench.done(Method::PUT, &english, save(0, &plain)).await;
    let only = json!({ "languages": ["en"] });
    let path = format!("/{}/versions", id_of(&template));
    bench.done(Method::POST, &path, Some(only)).await;

    let versions = saved_versions(&bench, &template).await;
    assert_eq!(versions.len(), texts.len() + 1);
    let marks: BTreeSet<&str> = versions.iter().map(|one| one.mark.as_str()).collect();
    assert_eq!(marks.len(), versions.len(), "each has a mark of its own");
}

#[tokio::test]
async fn people_who_save_at_once_share_one_version() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let path = path_of(&template, "de");
    bench
        .done(Method::PUT, &path, save(1, &words("Hello")))
        .await;
    let at_once = (0..10).map(|_| save_version(&bench, &template));
    let saved = join_all(at_once).await;
    assert!(saved.iter().all(|one| *one == saved[0]), "{saved:?}");
    assert_eq!(saved_versions(&bench, &template).await.len(), 1);
}

#[tokio::test]
async fn a_language_has_at_most_a_thousand_versions() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let txn = first_workspace(&bench.database).await;
    let last_but_one = version::ActiveModel {
        language: Set("de".to_owned()),
        ..a_version(&txn, id_of(&template), MOST_VERSIONS - 1)
    };
    let row = last_but_one.insert(txn.conn()).await;
    row.expect("a version");
    txn.commit().await.expect("kept");
    let path = path_of(&template, "de");
    bench
        .done(Method::PUT, &path, save(1, &words("The last")))
        .await;
    let last = save_version(&bench, &template).await;
    assert_eq!(last["number"], MOST_VERSIONS);
    assert_eq!(save_version(&bench, &template).await, last);

    bench
        .done(Method::PUT, &path, save(2, &words("One more")))
        .await;
    let sentence = "This template has 1000 versions in the language de, which is the most. Copy the template and go on in the copy.";
    let full = (409, "limit_reached".to_owned(), sentence.to_owned());
    let versions = format!("/{}/versions", id_of(&template));
    assert_eq!(bench.refusal(Method::POST, &versions, None).await, full);
    let mine = json!({ "revision": 3, "words": words("Mine"), "keepOther": true });
    let refusal = bench.refusal(Method::PUT, &path, Some(mine)).await;
    assert_eq!(refusal, full);
    let draft = bench.done(Method::GET, &path, None).await;
    assert_eq!(draft["words"], words("One more"), "nothing is lost");
}

#[tokio::test]
async fn a_draft_with_gaps_is_no_version_and_names_its_place() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let german = path_of(&template, "de");
    bench
        .done(Method::PUT, &german, save(1, &words("Hallo")))
        .await;
    let mut gap = words("");
    gap["blocks"][0]["content"]["line"] = json!([]);
    let english = path_of(&template, "en");
    bench.done(Method::PUT, &english, save(0, &gap)).await;

    let path = format!("/{}/versions", id_of(&template));
    let (status, answer) = bench.call(&bench.writer, Method::POST, &path, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(answer["message"], "Check the template.");
    let places: Vec<&str> = answer["errors"]
        .as_array()
        .expect("the places")
        .iter()
        .filter_map(|error| error["path"].as_str())
        .collect();
    assert_eq!(places, ["en.subject", "en.blocks.1"]);
    let versions = saved_versions(&bench, &template).await;
    assert!(
        versions.is_empty(),
        "none, not even of the one without gaps"
    );

    let absent = json!({ "languages": ["fr"] });
    let (status, code, _) = bench.refusal(Method::POST, &path, Some(absent)).await;
    assert_eq!((status, code.as_str()), (404, "not_found"));
}

#[tokio::test]
async fn the_list_says_which_version_is_in_use_and_who_approved_it() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let german = path_of(&template, "de");
    bench
        .done(Method::PUT, &german, save(1, &words("One")))
        .await;
    bench.approve(&template).await;
    bench
        .done(Method::PUT, &german, save(2, &words("Two")))
        .await;
    save_version(&bench, &template).await;
    let path = format!("/{}/versions", id_of(&template));
    let list = bench.done(Method::GET, &path, None).await;
    assert_eq!(list["total"], 2);
    let newest = &list["versions"][0];
    assert_eq!(
        (&newest["number"], &newest["inUse"]),
        (&json!(2), &json!(false))
    );
    let approved = &list["versions"][1];
    assert_eq!(approved["state"], "approved");
    assert_eq!(approved["inUse"], true);
    let approval = json!({ "by": { "kind": "person", "name": null }, "at": NOW });
    assert_eq!(approved["approval"], approval);

    let second = format!("{path}?limit=1&offset=1");
    let second = bench.done(Method::GET, &second, None).await;
    assert_eq!(second["versions"], json!([approved]));
    let english = format!("{path}?language=en");
    let none = bench.done(Method::GET, &english, None).await;
    assert_eq!(none["total"], 0);
}

/// A page of the list can stand for hundreds of long texts.
#[tokio::test]
async fn the_list_reads_no_word_of_a_text() {
    let database = database().await;
    let (db, sent) = database.app_counted().await;
    let bench = Bench::on(database, db);
    let template = bench.template("Spring").await;
    let path = path_of(&template, "de");
    bench
        .done(Method::PUT, &path, save(1, &words("Hello")))
        .await;
    save_version(&bench, &template).await;
    drop(sent.take());
    let path = format!("/{}/versions", id_of(&template));
    let list = bench.done(Method::GET, &path, None).await;
    assert_eq!(list["total"], 1);
    let read = sent.take();
    let of_versions = |one: &&String| one.contains("templates_versions");
    assert_eq!(
        read.iter().filter(of_versions).count(),
        2,
        "a page, a count"
    );
    let gives_rows = |one: &&String| !one.starts_with("SELECT COUNT(*)");
    for one in read.iter().filter(gives_rows) {
        for words in ["subject", "preview", "blocks", "findings"] {
            assert!(!one.contains(words), "{words}: {one}");
        }
    }
}

#[tokio::test]
async fn a_version_is_taken_up_and_the_draft_it_replaces_is_kept() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let german = path_of(&template, "de");
    bench
        .done(Method::PUT, &german, save(1, &words("One")))
        .await;
    let first = save_version(&bench, &template).await;
    bench
        .done(Method::PUT, &german, save(2, &words("Two")))
        .await;

    let path = format!("/{}/versions/{}/reuse", id_of(&template), id_of(&first));
    let stale = bench
        .refusal(Method::POST, &path, Some(json!({ "revision": 2 })))
        .await;
    assert_eq!((stale.0, stale.1.as_str()), (409, "changed_elsewhere"));
    let draft = bench
        .done(Method::POST, &path, Some(json!({ "revision": 3 })))
        .await;
    assert_eq!(draft["words"], words("One"));
    assert_eq!(draft["draft"]["revision"], 4);
    assert_eq!(draft["revision"], 4);
    let versions = saved_versions(&bench, &template).await;
    let kept: Vec<&Value> = versions.iter().map(|one| &one.subject).collect();
    assert_eq!(kept, [&stored("One"), &stored("Two")]);
    assert_eq!(draft["keptVersionId"], json!(versions[1].id));

    let other = bench.template("Summer").await;
    let path = format!("/{}/versions/{}", id_of(&other), id_of(&first));
    let refusal = bench.refusal(Method::GET, &path, None).await;
    let sentence = "This template has no such version.";
    assert_eq!(refusal, (404, "not_found".to_owned(), sentence.to_owned()));
}

/// Written words as a row keeps them.
fn stored(words: &str) -> Value {
    json!([{ "words": { "text": words } }])
}
