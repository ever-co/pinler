// SPDX-License-Identifier: Apache-2.0
//! Every kind of field with the values of `cases.json`, in two languages, from form data and from JSON.

#![allow(clippy::expect_used, reason = "a test stops where it fails")]

use ever_pinler_core::language::Language;
use ever_pinler_form_check::{Decision, Field, PageTexts, Sent, decide};
use serde::Deserialize;
use serde_json::{Value as Json, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cases {
    #[serde(rename = "what")]
    _what: String,
    fields: Vec<FieldCase>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FieldCase {
    field: Field,
    rows: Vec<Row>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    sent: Json,
    /// What is kept. Left out: nothing.
    value: Option<Json>,
    fault: Option<String>,
    en: Option<String>,
    de: Option<String>,
    /// The row counts in this language alone.
    only: Option<String>,
}

fn cases() -> Cases {
    serde_json::from_str(include_str!("cases.json")).expect("cases")
}

fn texts(language: &str) -> PageTexts {
    let file = match language {
        "en" => include_str!("../../../modules/forms/data/page-texts.en.yaml"),
        _ => include_str!("../../../modules/forms/data/page-texts.de.yaml"),
    };
    PageTexts::read(file).expect("sentences")
}

/// `{"repeat": [["a", 3], ["b", 1]]}` is `aaab`.
fn written_out(value: &Json) -> Json {
    let Some(parts) = value.get("repeat").and_then(Json::as_array) else {
        return value.clone();
    };
    let part = |part: &Json| {
        let count = part[1]
            .as_u64()
            .and_then(|count| usize::try_from(count).ok());
        part[0]
            .as_str()
            .expect("a text")
            .repeat(count.expect("a number"))
    };
    Json::String(parts.iter().map(part).collect())
}

fn from_form(id: &str, sent: &Json) -> Sent {
    let texts = match sent {
        Json::Array(texts) => texts.clone(),
        one => vec![one.clone()],
    };
    Sent::form(
        texts
            .iter()
            .map(|text| (id, text.as_str().expect("a text"))),
    )
}

fn from_json(id: &str, sent: &Json) -> Sent {
    Sent::json(json!({ id: sent }).as_object().expect("an object"))
}

fn check(case: &FieldCase, row: &Row, language: &str) {
    let (id, sent) = (case.field.id.as_str(), written_out(&row.sent));
    let spoken = Language::parse(language).expect("a language");
    let fields = [case.field.clone()];
    let decided: Decision = decide(&fields, &from_form(id, &sent), &spoken);
    let place = format!("{id} in {language}: {}", row.sent);
    let same = decide(&fields, &from_json(id, &sent), &spoken);
    assert_eq!(decided, same, "{place}: form data and JSON");

    let value = decided.values.get(&case.field.id);
    let value = value.map(|value| serde_json::to_value(value).expect("JSON"));
    let expected = row.value.as_ref().map(written_out);
    assert_eq!(value, expected, "{place}");
    let fault = decided.fault_at(&case.field.id);
    assert_eq!(
        fault.map(|fault| fault.code()),
        row.fault.as_deref(),
        "{place}"
    );
    let said = fault.map(|fault| texts(language).say(&fault));
    let right = if language == "en" { &row.en } else { &row.de };
    assert_eq!(said.as_ref(), right.as_ref(), "{place}");
}

#[test]
fn every_kind_of_field_decides_as_worked_out_by_hand() {
    for case in cases().fields {
        for row in &case.rows {
            let counts = |language: &&str| row.only.as_deref().is_none_or(|only| only == *language);
            for language in ["en", "de"].iter().filter(|language| counts(language)) {
                check(&case, row, language);
            }
        }
    }
}

#[test]
fn a_field_that_can_stay_empty_is_no_error() {
    let english = Language::parse("en").expect("a language");
    for case in cases().fields {
        let mut field = case.field;
        field.needed = false;
        let decided = decide(&[field.clone()], &Sent::default(), &english);
        assert!(decided.is_taken(), "{}", field.id);
        assert!(decided.dropped.is_empty(), "{}", field.id);
    }
}

#[test]
fn there_is_a_case_for_every_kind() {
    let kinds: std::collections::BTreeSet<String> = cases()
        .fields
        .iter()
        .map(|case| serde_json::to_value(&case.field).expect("JSON")["kind"].to_string())
        .collect();
    assert_eq!(kinds.len(), 17, "{kinds:?}");
}
