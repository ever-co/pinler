// SPDX-License-Identifier: Apache-2.0
//! Every text a person or an agent writes is kept whole at its limit and refused one character above it, in the words of
//! its operation. The texts are owls: one character each, which other counts take for two units or four bytes.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use super::outreach::{change, paste, ready};
use super::pitches::{BODY, LISTED, edit, id_of, write};
use super::world::World;
use crate::tables::kinds::ProspectState;

const NIL: &str = "00000000-0000-0000-0000-000000000000";

/// A text of so many characters.
fn owls(length: usize) -> String {
    let words = "Owl ";
    format!("{words}{}", "🦉".repeat(length - words.len()))
}

async fn patched(world: &World, path: &str, body: Value) -> Value {
    let (status, answer) = world.ask(Method::PATCH, path, Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{path}: {answer}");
    answer
}

#[tokio::test]
async fn a_list_a_sender_and_a_prospect_keep_their_texts_whole_at_the_limit() {
    let mut world = ready().await;
    let question = owls(300);
    let list = json!({ "revision": 0, "questions": [question], "competitors": [] });
    let saved = world.put("buyer-questions", list).await;
    assert_eq!(saved["questions"][0]["question"], question);

    let signs = json!({
        "name": owls(120), "company": owls(120), "postalAddress": owls(300), "optOut": owls(300)
    });
    let saved = world.put("outreach/sender", signs.clone()).await;
    assert_eq!(saved["sender"], signs);

    let origin = owls(300);
    let lines = json!({ "addresses": ["lists.example.net/top"], "note": origin });
    let (status, imported) = world
        .ask(Method::POST, "prospects/import", Some(lines))
        .await;
    assert_eq!(status, StatusCode::OK, "{imported}");
    let found = world.prospect("https://lists.example.net/top").await;
    assert_eq!(found["reasons"][0]["detail"], origin);

    let page = world.page(LISTED, ProspectState::Open).await;
    let skipped = json!({ "state": "skipped", "skipReason": owls(300) });
    let skipped = patched(&world, &format!("prospects/{page}"), skipped).await;
    assert_eq!(skipped["skipReason"], owls(300));
}

#[tokio::test]
async fn a_pitch_and_its_thread_keep_their_texts_whole_at_the_limit() {
    let mut world = ready().await;
    let page = world.page(LISTED, ProspectState::Shortlisted).await;
    let ask = json!({ "prospectId": page, "recipientName": owls(120) });
    let pitch = world.post("pitches", ask).await;
    assert_eq!(pitch["recipientName"], owls(120));
    let text = json!({ "subject": owls(200), "body": owls(5000) });
    let (status, written) = edit(&world, &pitch, text).await;
    assert_eq!(status, StatusCode::OK, "{written}");
    assert_eq!(
        (&written["subject"], &written["body"]),
        (&json!(owls(200)), &json!(owls(5000)))
    );
    let path = format!("pitches/{}", id_of(&pitch));
    let draft = json!({
        "revision": written["revision"], "subject": owls(200), "body": owls(5000)
    });
    let drafted = world.post(&format!("{path}/draft"), draft).await;
    assert_eq!(drafted["body"], owls(5000));
    let reason = json!({ "reason": owls(300) });
    let skipped = world.post(&format!("{path}/skip"), reason).await;
    assert_eq!(skipped["skipReason"], owls(300));

    let address = "https://lists.example.org/best-booking";
    let page = world.page(address, ProspectState::Shortlisted).await;
    let ask = json!({ "prospectId": page, "recipient": "sam@lists.example.org" });
    let pitch = world.post("pitches", ask).await;
    let written = write(&world, &pitch, BODY).await;
    let path = format!("pitches/{}", id_of(&pitch));
    let version = json!({ "contentHash": written["contentHash"] });
    world.post(&format!("{path}/approve"), version).await;
    let record = json!({
        "contentHash": written["contentHash"], "via": "copy", "note": owls(300)
    });
    let sent = world.post(&format!("{path}/sent"), record).await;
    assert_eq!(sent["sentNote"], owls(300));

    let thread = sent["threadId"].as_str().expect("its thread");
    let thread = format!("outreach/{thread}");
    let site = "https://lists.example.org/";
    let placed = format!("{site}{}", "a".repeat(2048 - site.len()));
    let kept = json!({ "note": owls(300), "placementUrl": placed });
    let kept = change(&world, &thread, kept).await;
    assert_eq!(
        (&kept["note"], &kept["placementUrl"]),
        (&json!(owls(300)), &json!(placed))
    );
    let reply = owls(20_000);
    paste(&world, &thread, json!({ "text": reply })).await;
    let read = world.get(&thread).await;
    assert_eq!(read["replies"][0]["text"], reply);
    let other = json!({ "recipient": "kim@lists.example.org", "recipientName": owls(120) });
    let other = world.post(&format!("{thread}/redirect"), other).await;
    assert_eq!(other["recipientName"], owls(120));
}

/// A text with one character too many, and what the answer says.
type TooLong = (Method, String, Value, &'static str);

const SHORT_NAME: &str = "recipientName must be shorter than or equal to 120 characters";
const SHORT_NOTE: &str = "Keep the note under 300 characters.";

fn step_of(kind: &str, step: &str) -> String {
    format!("{kind}/{NIL}{step}")
}

/// The questions, the sender and the pages of a project.
fn too_long_for_the_project() -> Vec<TooLong> {
    let sender = |name: &str, length: usize, sentence: &'static str| {
        let mut sender = json!({ "name": "Marie Laurent" });
        sender[name] = json!(owls(length));
        (Method::PUT, "outreach/sender".to_owned(), sender, sentence)
    };
    let list = json!({ "revision": 0, "questions": [owls(301)], "competitors": [] });
    let lines = json!({ "addresses": ["lists.example.net/top"], "note": owls(301) });
    let skipped = json!({ "state": "skipped", "skipReason": owls(301) });
    vec![
        (
            Method::PUT,
            "buyer-questions".to_owned(),
            list,
            "Keep each question between 1 and 300 characters.",
        ),
        sender(
            "name",
            121,
            "Give the sender's name in up to 120 characters.",
        ),
        sender(
            "company",
            121,
            "company must be shorter than or equal to 120 characters",
        ),
        sender(
            "postalAddress",
            301,
            "Keep the postal address under 300 characters.",
        ),
        sender("optOut", 301, "Keep the opt-out line under 300 characters."),
        (
            Method::POST,
            "prospects/import".to_owned(),
            lines,
            SHORT_NOTE,
        ),
        (
            Method::PATCH,
            step_of("prospects", ""),
            skipped,
            "Keep the reason between 1 and 300 characters.",
        ),
    ]
}

fn too_long_for_a_pitch() -> Vec<TooLong> {
    let changed = |change: Value, sentence: &'static str| {
        let mut body = json!({ "revision": 1 });
        for (name, value) in change.as_object().into_iter().flatten() {
            body[name] = value.clone();
        }
        (Method::PATCH, step_of("pitches", ""), body, sentence)
    };
    let written = |subject: usize, body: usize, sentence: &'static str| {
        let draft = json!({ "revision": 1, "subject": owls(subject), "body": owls(body) });
        (Method::POST, step_of("pitches", "/draft"), draft, sentence)
    };
    let prepared = json!({ "prospectId": NIL, "recipientName": owls(121) });
    let sent = json!({ "contentHash": "a".repeat(64), "via": "copy", "note": owls(301) });
    vec![
        (Method::POST, "pitches".to_owned(), prepared, SHORT_NAME),
        changed(json!({ "recipientName": owls(121) }), SHORT_NAME),
        changed(
            json!({ "subject": owls(201) }),
            "Keep the subject under 200 characters.",
        ),
        changed(
            json!({ "body": owls(5001) }),
            "Keep the pitch under 5000 characters.",
        ),
        written(201, 5000, "Keep the subject between 1 and 200 characters."),
        written(200, 5001, "Keep the pitch between 1 and 5000 characters."),
        (
            Method::POST,
            step_of("pitches", "/skip"),
            json!({ "reason": owls(301) }),
            "Say why you skip it, in up to 300 characters.",
        ),
        (Method::POST, step_of("pitches", "/sent"), sent, SHORT_NOTE),
    ]
}

fn too_long_for_a_thread() -> Vec<TooLong> {
    let site = "https://lists.example.org/";
    let placed = format!("{site}{}", "a".repeat(2049 - site.len()));
    let other = json!({ "recipient": "kim@lists.example.org", "recipientName": owls(121) });
    vec![
        (
            Method::PATCH,
            step_of("outreach", ""),
            json!({ "revision": 1, "note": owls(301) }),
            SHORT_NOTE,
        ),
        (
            Method::PATCH,
            step_of("outreach", ""),
            json!({ "revision": 1, "placementUrl": placed }),
            "Give the page that carries the mention as a web address.",
        ),
        (
            Method::POST,
            step_of("outreach", "/replies"),
            json!({ "text": owls(20_001) }),
            "Paste the reply, in up to 20,000 characters.",
        ),
        (
            Method::POST,
            step_of("outreach", "/redirect"),
            other,
            SHORT_NAME,
        ),
    ]
}

#[tokio::test]
async fn a_text_one_character_too_long_is_refused_in_the_words_of_its_operation() {
    let world = World::new().await;
    let all = [
        too_long_for_the_project(),
        too_long_for_a_pitch(),
        too_long_for_a_thread(),
    ];
    for (method, path, body, sentence) in all.into_iter().flatten() {
        let refused = world.refused(method, &path, Some(body)).await;
        assert_eq!(refused, (400, sentence.to_owned()), "{path}");
    }
}
