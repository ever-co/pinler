// SPDX-License-Identifier: Apache-2.0
//! The draft of a language: saved with its gaps, never over the words of somebody else, and discarded.

use futures_util::future::join_all;
use time::Duration;

use super::*;
use crate::tables::item;

const MARIA_WAS_FASTER: &str = "Maria changed this at 09:00 UTC, while you were writing.";

/// A text with this subject and one paragraph.
pub(super) fn words(subject: &str) -> Value {
    json!({
        "subject": [{ "kind": "words", "text": subject }],
        "preview": [],
        "blocks": [{ "content": { "kind": "text", "line": [{ "kind": "words", "text": "Hi" }] } }],
    })
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "a call takes the body it may have"
)]
pub(super) fn save(revision: i32, words: &Value) -> Option<Value> {
    Some(json!({ "revision": revision, "words": words }))
}

/// Where the text of a template in a language is.
pub(super) fn path_of(template: &Value, language: &str) -> String {
    format!("/{}/texts/{language}", id_of(template))
}

pub(super) async fn saved_versions(bench: &Bench, template: &Value) -> Vec<version::Model> {
    let txn = first_workspace(&bench.database).await;
    let versions = version::Entity::find()
        .filter(version::Column::ItemId.eq(id_of(template)))
        .order_by_asc(version::Column::Number);
    versions.all(txn.conn()).await.expect("the versions")
}

#[tokio::test]
async fn every_kind_of_block_comes_back_as_it_was_saved() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let path = path_of(&template, "de");
    let empty = bench.done(Method::GET, &path, None).await;
    let nothing = json!({ "subject": [], "preview": [], "blocks": [] });
    assert_eq!(empty["words"], nothing);
    assert_eq!(empty["draft"]["revision"], 1);

    let name = json!({
        "kind": "field",
        "field": "contact.first_name",
        "whenEmpty": { "kind": "say", "words": "there" },
    });
    let page = json!({
        "kind": "address",
        "address": "https://slotwise.example.com/start",
        "values": [{ "name": "plan", "field": "contact.plan" }],
    });
    let only_late = json!({ "field": "membership.late_welcome", "is": "yes" });
    let text = json!({ "kind": "words", "text": "Start", "bold": true });
    let blocks = [
        json!({ "kind": "heading", "size": "large", "line": [text] }),
        json!({ "kind": "text", "line": [
            { "kind": "words", "text": "Read more", "italic": true, "link": page },
            { "kind": "break" },
            { "kind": "when", "condition": only_late, "then": [name], "otherwise": [text] },
        ] }),
        json!({ "kind": "list", "numbered": true, "items": [[text], [name]] }),
        json!({ "kind": "quote", "line": [] }),
        json!({ "kind": "button", "line": [text], "to": { "kind": "given", "field": "links.confirm" } }),
        json!({ "kind": "picture", "picture": Uuid::from_u128(5), "words": "Two people", "to": page }),
        json!({ "kind": "line" }),
        json!({ "kind": "space", "height": 24 }),
        json!({ "kind": "columns", "columns": [[{ "content": { "kind": "line" } }], []] }),
        json!({
            "kind": "personal",
            "place": "opening",
            "about": "why this fits their work",
            "sentences": 2,
            "otherwise": [text],
        }),
    ];
    let mut blocks: Vec<Value> = blocks.iter().map(|one| json!({ "content": one })).collect();
    blocks[0]["when"] = json!({ "field": "contact.company", "is": "not-known" });
    let written = json!({ "subject": [name], "preview": [text_of("Soon")], "blocks": blocks });
    let saved = bench.done(Method::PUT, &path, save(1, &written)).await;
    assert_eq!(saved["words"], written);
    assert_eq!(saved["draft"]["revision"], 2);
    let read = bench.done(Method::GET, &path, None).await;
    assert_eq!(
        (&read["words"], &read["draft"]),
        (&saved["words"], &saved["draft"])
    );

    let again = bench.done(Method::PUT, &path, save(2, &written)).await;
    assert_eq!(again, saved, "the same words are no change");
}

fn text_of(words: &str) -> Value {
    json!({ "kind": "words", "text": words })
}

#[tokio::test]
async fn twenty_saves_at_once_leave_one_winner() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let path = path_of(&template, "de");
    let saves = (0..20).map(|number| {
        let words = words(&format!("Number {number}"));
        let input = save(1, &words);
        let sent = bench.call(&bench.writer, Method::PUT, &path, input);
        async move { (words, sent.await) }
    });
    let mut won = Vec::new();
    let mut lost = 0;
    for (words, (status, answer)) in join_all(saves).await {
        if status == StatusCode::OK {
            won.push(words);
            continue;
        }
        assert_eq!(status, StatusCode::CONFLICT, "{answer}");
        assert_eq!(answer["code"], "changed_elsewhere");
        assert_eq!(answer["message"], MARIA_WAS_FASTER);
        assert_eq!(answer["revision"], 2);
        lost += 1;
    }
    assert_eq!((won.len(), lost), (1, 19));
    let kept = bench.done(Method::GET, &path, None).await;
    assert_eq!(kept["words"], won[0]);
    assert_eq!(kept["draft"]["revision"], 2);
}

#[tokio::test]
async fn keep_mine_keeps_the_words_of_the_other_one_as_a_version() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let path = path_of(&template, "de");
    let of_maria = words("From Maria");
    bench.done(Method::PUT, &path, save(1, &of_maria)).await;

    let jo = works_as(&jo(), Role::Editor);
    let of_jo = words("From Jo");
    let (status, refused) = bench.call(&jo, Method::PUT, &path, save(1, &of_jo)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(refused["message"], MARIA_WAS_FASTER);
    assert_eq!(saved_versions(&bench, &template).await.len(), 0);

    let mine = json!({ "revision": refused["revision"], "words": of_jo, "keepOther": true });
    let (status, kept) = bench.call(&jo, Method::PUT, &path, Some(mine)).await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    assert_eq!(kept["words"], of_jo);
    assert_eq!(kept["draft"]["changedBy"]["name"], "Jo");
    let versions = saved_versions(&bench, &template).await;
    let [version] = versions.as_slice() else {
        unreachable!("one version, not {versions:?}");
    };
    assert_eq!(version.number, 1);
    assert_eq!(
        version.subject,
        json!([{ "words": { "text": "From Maria" } }])
    );
    assert_eq!(version.created_by, json!({ "person": maria().id }));
    assert_eq!(kept["draft"]["state"], "draft", "nobody approved it");
}

#[tokio::test]
async fn a_text_that_cannot_stand_is_refused_with_its_place() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let path = path_of(&template, "de");
    let edge = words(&"a".repeat(200));
    bench.done(Method::PUT, &path, save(1, &edge)).await;

    let long = words(&"a".repeat(201));
    let (status, answer) = bench
        .call(&bench.writer, Method::PUT, &path, save(2, &long))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(answer["message"], "Check the template.");
    let sentence = "This text is too long: 201 of 200 characters.";
    assert_eq!(
        answer["errors"][0],
        json!({ "path": "subject", "message": sentence })
    );

    let to_http = json!({ "kind": "address", "address": "http://example.com" });
    let wrong = [
        json!({ "kind": "button", "line": [text_of("Start")], "to": to_http }),
        json!({ "kind": "html", "text": "<b>Hi</b>" }),
        json!({ "kind": "space", "height": 200 }),
        json!({ "kind": "text", "line": [{ "kind": "field", "field": "First name" }] }),
    ];
    for content in wrong {
        let mut written = words("Hello");
        written["blocks"][0]["content"] = content.clone();
        let (status, answer) = bench
            .call(&bench.writer, Method::PUT, &path, save(2, &written))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{content}");
        let place = answer["errors"][0]["path"].as_str().unwrap_or_default();
        assert!(place.contains("blocks"), "{content}: {answer}");
    }
    let mut written = words("Hello");
    written["blocks"][0]["content"]["color"] = json!("red");
    let (status, _, sentence) = bench.refusal(Method::PUT, &path, save(2, &written)).await;
    assert_eq!(status, 400);
    assert!(sentence.contains("`color`"), "{sentence}");
    let kept = bench.done(Method::GET, &path, None).await;
    assert_eq!(kept["words"], edge);
}

#[tokio::test]
async fn a_template_has_at_most_twenty_languages() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let languages = [
        "en", "fr", "es", "it", "nl", "pt", "pt-BR", "pl", "cs", "sk", "da", "sv", "fi", "nb",
        "ro", "hu", "bg", "el", "tr",
    ];
    let words = words("Hello");
    for language in languages {
        let path = path_of(&template, language);
        let made = bench.done(Method::PUT, &path, save(0, &words)).await;
        assert_eq!(made["draft"]["revision"], 1, "{language}");
    }
    let path = path_of(&template, "uk");
    let (status, code, sentence) = bench.refusal(Method::PUT, &path, save(0, &words)).await;
    assert_eq!((status, code.as_str()), (409, "limit_reached"));
    assert_eq!(
        sentence,
        "This template has 20 languages. Discard one first."
    );

    let taken = path_of(&template, "en");
    let (status, code, _) = bench.refusal(Method::PUT, &taken, save(0, &words)).await;
    assert_eq!((status, code.as_str()), (409, "changed_elsewhere"));
    let (status, code, _) = bench.refusal(Method::PUT, &path, save(3, &words)).await;
    assert_eq!((status, code.as_str()), (404, "not_found"));
    for language in ["german", "DE", "de-1"] {
        let path = path_of(&template, language);
        let (status, _, _) = bench.refusal(Method::GET, &path, None).await;
        assert_eq!(status, 400, "{language}");
    }
}

#[tokio::test]
async fn languages_begun_at_once_are_no_more_than_twenty() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let words = words("Hello");
    let saves = (b'a'..=b'y').map(|letter| {
        let path = path_of(&template, &format!("en-X{}", char::from(letter)));
        let (bench, input) = (&bench, save(0, &words));
        async move { bench.call(&bench.writer, Method::PUT, &path, input).await }
    });
    let answers = join_all(saves).await;
    let made = answers.iter().filter(|(status, _)| status.is_success());
    assert_eq!(made.count(), 19, "beside the main one");
    let refused = answers
        .iter()
        .filter(|(_, answer)| answer["code"] == "limit_reached");
    assert_eq!(refused.count(), 6);
}

#[tokio::test]
async fn a_discarded_draft_says_again_what_is_in_use_or_its_language_goes() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let german = path_of(&template, "de");
    let english = path_of(&template, "en");
    bench
        .done(Method::PUT, &german, save(1, &words("Fertig")))
        .await;
    bench
        .done(Method::PUT, &english, save(0, &words("Ready")))
        .await;

    let main = format!("{german}?revision=2");
    let refusal = bench.refusal(Method::DELETE, &main, None).await;
    let sentence = "This is the main language of the template. Choose another one first, or delete the template.";
    assert_eq!(
        refusal,
        (409, "main_language".to_owned(), sentence.to_owned())
    );

    bench.approve(&json!({ "id": template["id"] })).await;
    bench
        .done(Method::PUT, &german, save(2, &words("Anders")))
        .await;
    let stale = bench.refusal(Method::DELETE, &main, None).await;
    assert_eq!((stale.0, stale.1.as_str()), (409, "changed_elsewhere"));
    let (status, _) = bench
        .call(
            &bench.writer,
            Method::DELETE,
            &format!("{german}?revision=3"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let back = bench.done(Method::GET, &german, None).await;
    assert_eq!(back["words"], words("Fertig"));
    assert_eq!(back["draft"]["state"], "approved");

    let (status, _) = bench
        .call(
            &bench.writer,
            Method::DELETE,
            &format!("{english}?revision=1"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, code, _) = bench.refusal(Method::GET, &english, None).await;
    assert_eq!((status, code.as_str()), (404, "not_found"));
}

#[tokio::test]
async fn a_saved_draft_brings_its_template_to_the_top_and_leaves_its_revision() {
    let bench = Bench::new().await;
    let first = bench.template("First").await;
    bench.host.clock().advance(Duration::MINUTE);
    bench.template("Second").await;
    assert_eq!(bench.names("").await, ["Second", "First"]);
    bench.host.clock().advance(Duration::MINUTE);
    let path = path_of(&first, "de");
    bench
        .done(Method::PUT, &path, save(1, &words("Hello")))
        .await;
    assert_eq!(bench.names("").await, ["First", "Second"]);
    let txn = first_workspace(&bench.database).await;
    let row = item::Entity::find().filter(item::Column::Id.eq(id_of(&first)));
    let row = row
        .one(txn.conn())
        .await
        .expect("an answer")
        .expect("a row");
    assert_eq!(
        row.revision, 1,
        "whoever renames it now overwrites no words"
    );
}

#[tokio::test]
async fn the_words_of_an_audience_are_written_on_its_page() {
    let bench = Bench::new().await;
    let confirmation = json!({ "id": bench.text_of_an_audience().await });
    let path = path_of(&confirmation, "en");
    let steps = [
        (Method::PUT, path.clone(), save(0, &words("Hello"))),
        (Method::DELETE, format!("{path}?revision=1"), None),
    ];
    for (method, path, body) in steps {
        let (status, code, _) = bench.refusal(method, &path, body).await;
        assert_eq!((status, code.as_str()), (409, "belongs_elsewhere"));
    }
}

/// An editor may hand the same words over in several pieces. Nobody sees a difference, so there is none.
#[tokio::test]
async fn words_of_one_look_are_one_piece() {
    let bench = Bench::new().await;
    let template = bench.template("Spring").await;
    let path = path_of(&template, "de");
    let mut in_pieces = words("Hello");
    in_pieces["subject"] = json!([
        { "kind": "words", "text": "Hel" },
        { "kind": "words", "text": "" },
        { "kind": "words", "text": "lo" },
    ]);
    let kept = bench.done(Method::PUT, &path, save(1, &in_pieces)).await;
    assert_eq!(kept["words"], words("Hello"));
    let again = bench
        .done(Method::PUT, &path, save(2, &words("Hello")))
        .await;
    assert_eq!(again["draft"]["revision"], 2, "nothing changed");
}
