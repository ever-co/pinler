// SPDX-License-Identifier: Apache-2.0
//! What is shown, what is dropped, and what a program can send that a page cannot.

#![allow(clippy::expect_used, reason = "a test stops where it fails")]

use ever_pinler_core::language::Language;
use ever_pinler_form_check::{ANSWER_BYTES, Decision, Field, Sent, decide};
use serde_json::{Value as Json, json};

fn fields(json: Json) -> Vec<Field> {
    serde_json::from_value(json).expect("fields")
}

fn demo() -> Vec<Field> {
    fields(json!([
        { "id": "topic", "kind": "choose-one", "label": { "en": "Topic" }, "needed": true, "choices": [
            { "id": "demo", "label": { "en": "A demo" } },
            { "id": "other", "label": { "en": "Something else" } },
        ] },
        { "id": "when", "kind": "choose-one", "label": { "en": "When?" }, "needed": true,
          "show_when": { "field": "topic", "choice": "demo" },
          "choices": [{ "id": "soon", "label": { "en": "Soon" } }] },
        { "id": "why", "kind": "short-text", "label": { "en": "Why so soon?" }, "needed": true,
          "show_when": { "field": "when", "choice": "soon" } },
        { "id": "call", "kind": "yes-no", "label": { "en": "Call me" } },
        { "id": "phone", "kind": "phone", "label": { "en": "Phone" }, "needed": true,
          "show_when": { "field": "call" } },
    ]))
}

fn decided(fields: &[Field], sent: &Json) -> Decision {
    let english = Language::parse("en").expect("a language");
    decide(
        fields,
        &Sent::json(sent.as_object().expect("an object")),
        &english,
    )
}

fn codes(decision: &Decision) -> Vec<(&str, &str)> {
    let wrong = decision.wrong.iter();
    wrong
        .map(|one| (one.field.as_str(), one.fault.code()))
        .collect()
}

#[test]
fn a_field_that_does_not_show_is_neither_needed_nor_kept() {
    let decision = decided(
        &demo(),
        &json!({ "topic": "other", "when": "soon", "why": "x", "phone": "123456" }),
    );
    assert!(decision.is_taken());
    assert_eq!(decision.dropped, ["phone", "when", "why"]);
    let kept = serde_json::to_value(&decision.values).expect("JSON");
    assert_eq!(kept, json!({ "topic": "other", "call": false }));
}

#[test]
fn a_field_that_shows_is_needed() {
    let decision = decided(
        &demo(),
        &json!({ "topic": "demo", "when": "soon", "call": true }),
    );
    assert_eq!(codes(&decision), [("why", "needed"), ("phone", "needed")]);
    let decision = decided(&demo(), &json!({ "topic": "demo", "why": "x" }));
    assert_eq!(codes(&decision), [("when", "needed_choice")]);
    assert_eq!(
        decision.dropped,
        ["why"],
        "it depends on a field without an answer"
    );
}

#[test]
fn a_name_without_a_field_is_dropped_and_says_so() {
    let sent = json!({ "topic": "other", "colour": "red", "empty": "", "topic2": { "a": 1 } });
    let decision = decided(&demo(), &sent);
    assert!(decision.is_taken());
    assert_eq!(decision.dropped, ["colour", "topic2"]);
}

#[test]
fn a_program_can_send_numbers_and_truth_values() {
    let fields = fields(json!([
        { "id": "seats", "kind": "number", "label": { "en": "Seats" } },
        { "id": "text", "kind": "short-text", "label": { "en": "Text" } },
        { "id": "call", "kind": "yes-no", "label": { "en": "Call me" } },
        { "id": "phone", "kind": "phone", "label": { "en": "Phone" } },
    ]));
    let decision = decided(
        &fields,
        &json!({ "seats": 1.234, "text": 12, "call": true, "phone": 4_930_123_456_u64 }),
    );
    let kept = serde_json::to_value(&decision.values).expect("JSON");
    assert_eq!(
        kept,
        json!({ "seats": 1.234, "text": "12", "call": true, "phone": "4930123456" })
    );

    let odd = json!({ "seats": { "a": 1 }, "text": [{ "a": 1 }], "call": [[true]], "phone": null });
    let decision = decided(&fields, &odd);
    assert_eq!(
        codes(&decision),
        [("seats", "odd"), ("text", "odd"), ("call", "odd")]
    );
    assert_eq!(
        codes(&decided(&fields, &json!({ "seats": 0.0001 }))),
        [("seats", "number")]
    );
}

#[test]
fn an_answer_has_a_size_of_its_own() {
    let many: Vec<Json> = (0..30)
        .map(|place| json!({ "id": format!("text-{place}"), "kind": "long-text", "label": { "en": "Text" } }))
        .collect();
    let fields = fields(Json::Array(many));
    let sent = |sign: &str| -> Json {
        let text = |place: usize| (format!("text-{place}"), Json::String(sign.repeat(5_000)));
        Json::Object((0..30).map(text).collect())
    };
    assert!(decided(&fields, &sent("a")).is_taken(), "150,000 bytes");
    let decision = decided(&fields, &sent("\u{20ac}"));
    let size = 30 * 5_000 * "\u{20ac}".len();
    assert!(size > ANSWER_BYTES);
    let found: Vec<&str> = decision.wrong.iter().map(|one| one.fault.code()).collect();
    assert_eq!(found, ["too_large"]);
}

#[test]
fn a_day_is_read_in_the_digits_of_other_scripts() {
    let fields = fields(json!([{ "id": "day", "kind": "day", "label": { "ar": "اليوم" } }]));
    let decision = decided(&fields, &json!({ "day": "٢٠٢٧-٠٣-٠٤" }));
    assert_eq!(
        serde_json::to_value(&decision.values).expect("JSON"),
        json!({ "day": "2027-03-04" })
    );
}

#[test]
fn beside_news_stands_the_text_that_a_person_approved() {
    let field: Field = serde_json::from_value(json!({
        "id": "news",
        "kind": "news",
        "audience": "0198c0de-0000-7000-8000-000000000001",
        "texts": {
            "de": { "id": "0198c0de-0000-7000-8000-000000000002", "text": "Neuigkeiten per E-Mail" },
            "en": { "id": "0198c0de-0000-7000-8000-000000000003", "text": "Email me news" },
        },
    }))
    .expect("a field");
    let read = |tag: &str| field.label_in(&Language::parse(tag).expect("a language"));
    assert_eq!(
        [read("en"), read("de"), read("fr")],
        [
            "Email me news",
            "Neuigkeiten per E-Mail",
            "Neuigkeiten per E-Mail"
        ]
    );
}

#[test]
fn a_tick_is_read_in_one_way() {
    let sent = Sent::form([("a", "yes"), ("b", "on"), ("c", "no"), ("d", "perhaps")]);
    let ticked = ["a", "b", "c", "d", "e"].map(|name| sent.is_ticked(name));
    assert_eq!(ticked, [true, true, false, false, false]);
}
