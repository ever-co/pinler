// SPDX-License-Identifier: Apache-2.0
//! The structured data tool answers what the old functions answered.

use ever_pinler_golden_cases::{
    CaseText, Cases, GoldenError, cases, check_calls, check_refusals, with_digests,
};
use ever_pinler_structured_data::{StructuredData, structured_data};
use serde::Deserialize;
use serde_json::{Value, json};

/// The arguments of the old function. The fields could be left out.
#[derive(Deserialize)]
#[serde(untagged)]
enum Asked {
    KindAndFields(String, Value),
    Kind([String; 1]),
}

fn answers(cases: Cases<'_>) -> Result<(), GoldenError> {
    check_refusals(cases, |asked: Asked| {
        let made = match asked {
            Asked::KindAndFields(kind, fields) => structured_data(&kind, &fields),
            Asked::Kind([kind]) => structured_data(&kind, &Value::Null),
        };
        made.map(|made| with_digests(json!(made)))
    })
}

#[test]
fn kinds_and_fields() -> Result<(), GoldenError> {
    answers(cases!("public-tools/schema-kinds"))
}

#[test]
fn articles_and_their_dates() -> Result<(), GoldenError> {
    answers(cases!("public-tools/schema-article"))?;
    answers(cases!("public-tools/schema-dates"))
}

#[test]
fn questions_with_answers() -> Result<(), GoldenError> {
    answers(cases!("public-tools/schema-faq"))
}

#[test]
fn question_pages() -> Result<(), GoldenError> {
    answers(cases!("public-tools/schema-qa"))
}

/// The old builders answered without the script tag.
fn without_script(made: &StructuredData) -> Value {
    with_digests(json!({ "json": made.json, "text": made.text, "issues": made.issues }))
}

#[test]
fn every_call_of_the_old_tests() -> Result<(), GoldenError> {
    let old = cases!("public-tools/text-old-tests");
    for (kind, function) in [("article", "articleSchema"), ("qa", "qaSchema")] {
        check_calls(old, function, |(fields,): (Value,)| {
            structured_data(kind, &fields).map(|made| without_script(&made))
        })?;
    }
    let unclosed = [format!("<span>x</span> {}", "<a".repeat(100_000))];
    check_calls(old, "faqSchema", |(mut fields,): (Value,)| {
        let items = fields["items"].as_array_mut();
        for item in items.into_iter().flatten() {
            let answer: CaseText = serde_json::from_value(item["answer"].take()).unwrap();
            item["answer"] = Value::from(answer.among(&unclosed));
        }
        structured_data("faq", &fields).map(|made| without_script(&made))
    })?;
    check_calls(old, "structuredData", |asked: Asked| match asked {
        Asked::KindAndFields(kind, fields) => structured_data(&kind, &fields),
        Asked::Kind([kind]) => structured_data(&kind, &Value::Null),
    })
}

#[test]
fn members_keep_their_order() {
    let file: Value = serde_json::from_str(cases!("public-tools/text-member-order").text).unwrap();
    let all = file["cases"].as_array().unwrap().iter();
    for case in all.filter(|case| case["input"][0] == "structuredData") {
        let kind = case["input"][1].as_str().unwrap();
        let made = structured_data(kind, &case["input"][2]).unwrap();
        let text = Value::from(serde_json::to_string(&made).unwrap());
        assert_eq!(with_digests(text), case["output"], "{}", case["name"]);
    }
}
