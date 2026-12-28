// SPDX-License-Identifier: Apache-2.0
//! Fields that make no form, each with its place.

#![allow(clippy::expect_used, reason = "a test stops where it fails")]

use ever_pinler_core::language::Language;
use ever_pinler_form_check::{
    Field, check_fields, missing_words, needed_count, offers_too_many_audiences,
};
use serde_json::{Value as Json, json};

fn fields(json: Json) -> Vec<Field> {
    serde_json::from_value(json).expect("fields")
}

fn paths(json: Json) -> Vec<String> {
    let problems = check_fields(&fields(json));
    problems.into_iter().map(|problem| problem.path).collect()
}

fn news(id: &str, audience: u8) -> Json {
    json!({ "id": id, "kind": "news", "audience": format!("0198c0de-0000-7000-8000-0000000000{audience:02}") })
}

#[test]
fn a_form_in_order_has_no_problem() {
    let choices = json!([{ "id": "a", "label": { "en": "A" }, "tag": "a" }]);
    let form = json!([
        { "id": "email", "kind": "email", "label": { "en": "E-mail" }, "needed": true },
        { "id": "one", "kind": "choose-one", "label": { "en": "One" }, "choices": choices, "goes_to": "tags" },
        { "id": "text", "kind": "short-text", "label": { "en": "Text" }, "goes_to": { "own-field": "seats" },
          "show_when": { "field": "one", "choice": "a" } },
        news("news", 1),
        { "id": "campaign", "kind": "hidden", "value": { "from-address": "c" }, "show_when": { "field": "news" } },
    ]);
    assert_eq!(paths(form.clone()), Vec::<String>::new());
    let kept = serde_json::to_value(fields(form.clone())).expect("JSON");
    assert_eq!(kept, form, "a field is kept as it was written");
}

#[test]
fn each_mistake_is_named_with_its_place() {
    let long = "x".repeat(201);
    let choice = |id: &str| json!({ "id": id, "label": { "en": id } });
    let rows = [
        (
            json!([{ "id": "a", "kind": "name" }, { "id": "a", "kind": "company" }]),
            "fields.1.id",
        ),
        (
            json!([{ "id": "a", "kind": "email" }, { "id": "b", "kind": "email" }]),
            "fields.1.kind",
        ),
        (
            json!([{ "id": "a", "kind": "name", "label": { "en": long } }]),
            "fields.0.label.en",
        ),
        (
            json!([{ "id": "a", "kind": "name", "help": { "de": "x".repeat(501) } }]),
            "fields.0.help.de",
        ),
        (
            json!([{ "id": "a", "kind": "number", "least": 2, "most": 1 }]),
            "fields.0.most",
        ),
        (
            json!([{ "id": "a", "kind": "day", "from": "2027-03-02", "until": "2027-03-01" }]),
            "fields.0.until",
        ),
        (
            json!([{ "id": "a", "kind": "choose-one", "choices": [] }]),
            "fields.0.choices",
        ),
        (
            json!([{ "id": "a", "kind": "choose-one", "choices": [choice("x"), choice("x")] }]),
            "fields.0.choices.1.id",
        ),
        (
            json!([{ "id": "a", "kind": "choose-several", "choices": [choice("x")], "at_most": 2 }]),
            "fields.0.at_most",
        ),
        (
            json!([{ "id": "a", "kind": "choose-several", "choices": [choice("x")], "at_most": 0 }]),
            "fields.0.at_most",
        ),
        (
            json!([{ "id": "a", "kind": "hidden", "needed": true, "value": { "fixed": "x" } }]),
            "fields.0.needed",
        ),
        (
            json!([{ "id": "a", "kind": "hidden", "value": { "fixed": " " } }]),
            "fields.0.value",
        ),
        (
            json!([{ "id": "a", "kind": "hidden", "value": { "fixed": "x" }, "goes_to": { "own-field": "x" } }]),
            "fields.0.goes_to",
        ),
        (
            json!([{ "id": "a", "kind": "short-text", "goes_to": "tags" }]),
            "fields.0.goes_to",
        ),
        (
            json!([{ "id": "a", "kind": "short-text", "show_when": { "field": "b" } }, { "id": "b", "kind": "yes-no" }]),
            "fields.0.show_when.field",
        ),
        (
            json!([{ "id": "a", "kind": "name" }, { "id": "b", "kind": "short-text", "show_when": { "field": "a" } }]),
            "fields.1.show_when.field",
        ),
        (
            json!([{ "id": "a", "kind": "yes-no" }, { "id": "b", "kind": "short-text", "show_when": { "field": "a", "choice": "x" } }]),
            "fields.1.show_when.choice",
        ),
        (
            json!([{ "id": "a", "kind": "choose-one", "choices": [choice("x")] }, { "id": "b", "kind": "short-text", "show_when": { "field": "a", "choice": "y" } }]),
            "fields.1.show_when.choice",
        ),
        (
            json!([{ "id": "a", "kind": "choose-one", "choices": [choice("x")] }, { "id": "b", "kind": "short-text", "show_when": { "field": "a" } }]),
            "fields.1.show_when.choice",
        ),
    ];
    for (form, path) in rows {
        assert_eq!(paths(form.clone()), [path], "{form}");
    }
}

#[test]
fn nobody_has_to_join_an_audience_to_send_a_form() {
    let mut tick = news("news", 1);
    tick["needed"] = json!(true);
    assert_eq!(paths(json!([tick])), ["fields.0.needed"]);
    let mut tick = news("news", 1);
    tick["label"] = json!({ "en": "Yes, send me news" });
    assert_eq!(paths(json!([tick])), ["fields.0.label"]);
}

#[test]
fn three_audiences_and_no_one_twice() {
    let offers = |audiences: &[u8]| {
        let ticks = audiences.iter().enumerate();
        let ticks = ticks.map(|(place, audience)| news(&format!("news-{place}"), *audience));
        offers_too_many_audiences(&fields(Json::Array(ticks.collect())))
    };
    assert!(!offers(&[]) && !offers(&[1, 2, 3]));
    assert!(offers(&[1, 2, 3, 4]) && offers(&[1, 1]));
}

#[test]
fn more_than_thirty_fields_are_refused_as_a_whole() {
    let many = |count: usize| {
        let field = |place: usize| json!({ "id": format!("f{place}"), "kind": "short-text" });
        paths(Json::Array((0..count).map(field).collect()))
    };
    assert_eq!(many(30), Vec::<String>::new());
    assert_eq!(many(31), ["fields"]);
}

#[test]
fn words_that_are_missing_in_a_language_are_listed() {
    let form = fields(json!([
        { "id": "a", "kind": "short-text", "label": { "en": "A", "de": " " }, "help": { "de": "Hilfe" }, "needed": true },
        { "id": "b", "kind": "choose-one", "label": { "en": "B", "de": "B" }, "choices": [{ "id": "x", "label": { "en": "X" } }] },
        { "id": "c", "kind": "hidden", "value": { "fixed": "x" } },
        news("news", 1),
    ]));
    let languages = ["en", "de"].map(|name| Language::parse(name).expect("a language"));
    let missing = missing_words(&form, &languages);
    let missing: Vec<String> = missing
        .iter()
        .map(|one| format!("{} {}", one.language, one.path))
        .collect();
    assert_eq!(
        missing,
        [
            "de fields.0.label",
            "en fields.0.help",
            "de fields.1.choices.0.label"
        ]
    );
    assert_eq!(needed_count(&form), 1);
}

#[test]
fn a_name_has_small_letters_digits_and_hyphens() {
    for wrong in ["", "A", "1a", "a b", "a--b", "-a", "a_b", "ä"] {
        assert!(
            serde_json::from_value::<Field>(json!({ "id": wrong, "kind": "name" })).is_err(),
            "{wrong}"
        );
    }
    assert!(
        serde_json::from_value::<Field>(json!({ "id": "a".repeat(41), "kind": "name" })).is_err()
    );
    assert!(serde_json::from_value::<Field>(json!({ "id": "a", "kind": "password" })).is_err());
}
