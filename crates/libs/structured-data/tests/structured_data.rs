// SPDX-License-Identifier: Apache-2.0
//! What the old tests of the structured data tool asked for, one test for each of them.
#![expect(clippy::unwrap_used, reason = "a test stops where it fails")]

use std::time::{Duration, Instant};

use ever_pinler_structured_data::{Severity, StructuredData, structured_data};
use serde_json::{Value, json};

/// The old tests stopped the clock here. Code built without optimisation gets ten times as long, which a step that reads
/// the rest of the text again and again would still not keep.
const SOON: Duration = Duration::from_millis(if cfg!(debug_assertions) { 15_000 } else { 1500 });

fn made(kind: &str, fields: &Value) -> StructuredData {
    structured_data(kind, fields).unwrap()
}

/// Each problem as `error:field` or `warning:field`.
fn problems(made: &StructuredData) -> Vec<String> {
    let named = made.issues.iter().map(|issue| {
        let severity = match issue.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        format!("{severity}:{}", issue.field)
    });
    named.collect()
}

fn article() -> Value {
    json!({
        "type": "BlogPosting",
        "headline": "How to write a robots.txt file",
        "url": "https://example.com/blog/robots",
        "imageUrls": ["https://example.com/images/robots.png"],
        "datePublished": "2026-03-14T09:30:00+01:00",
        "dateModified": "2026-03-15",
        "authors": [{ "name": "Alex Doe", "url": "https://example.com/team/alex" }],
        "publisherName": "Example Media",
        "publisherLogoUrl": "https://example.com/logo.png",
    })
}

fn article_with(name: &str, value: &str) -> StructuredData {
    let mut fields = article();
    fields[name] = Value::from(value);
    made("article", &fields)
}

#[test]
fn an_article_leaves_empty_fields_out() {
    let made = article_with("description", " ");
    assert_eq!(made.issues, []);
    let data = json!(made.json);
    assert_eq!(data["@type"], "BlogPosting");
    assert_eq!(data.get("description"), None);
    assert_eq!(
        data["author"],
        json!({ "@type": "Person", "name": "Alex Doe", "url": "https://example.com/team/alex" })
    );
    assert_eq!(made.text, serde_json::to_string_pretty(&made.json).unwrap());
}

#[test]
fn errors_and_warnings_of_an_article() {
    let flawed = made(
        "article",
        &json!({
            "headline": "",
            "url": "/blog",
            "imageUrls": [],
            "datePublished": "2026-03-14T09:30",
            "dateModified": "2026-03-13",
            "authors": [{ "url": "team/sam" }],
        }),
    );
    assert_eq!(
        problems(&flawed),
        [
            "error:headline",
            "error:url",
            "warning:imageUrls",
            "warning:datePublished",
            "error:dateModified",
            "error:authors[0].name",
            "error:authors[0].url",
        ]
    );
    assert_eq!(
        flawed.issues[2].message,
        "Add at least one image; rich results need one."
    );
    let long = article_with("headline", &"a".repeat(111));
    assert_eq!(problems(&long), ["warning:headline"]);
    let broken = article_with("datePublished", "14/03/2026");
    assert_eq!(problems(&broken), ["error:datePublished"]);
}

#[test]
fn questions_with_errors_copies_and_refused_tags() {
    let made_of = |items: Value| made("faq", &json!({ "items": items }));
    let answered = made_of(json!([
        { "question": "Is it free?", "answer": "Yes, <strong>always</strong>." },
        { "question": "", "answer": "" },
        { "question": "is it FREE?", "answer": "<span>Still</span> yes." },
        { "question": "Why?", "answer": "" },
    ]));
    assert_eq!(
        problems(&answered),
        [
            "warning:items[2].question",
            "warning:items[2].answer",
            "error:items[3].answer",
        ]
    );
    assert!(answered.issues[1].message.contains("uses <span>."));
    let questions = &json!(answered.json)["mainEntity"];
    assert_eq!(questions.as_array().map(Vec::len), Some(3));
    assert_eq!(
        questions[0],
        json!({
            "@type": "Question",
            "name": "Is it free?",
            "acceptedAnswer": { "@type": "Answer", "text": "Yes, <strong>always</strong>." },
        })
    );
    assert_eq!(problems(&made_of(json!([]))), ["error:items"]);
}

#[test]
fn a_long_answer_of_unclosed_tags_takes_linear_time() {
    let answer = format!("<span>x</span> {}", "<a".repeat(100_000));
    let started = Instant::now();
    let answered = made(
        "faq",
        &json!({ "items": [{ "question": "Q?", "answer": answer }] }),
    );
    let taken = started.elapsed();
    assert!(answered.issues[0].message.contains("uses <span>."));
    assert!(taken < SOON, "the check took {taken:?}");
}

#[test]
fn a_question_page_splits_accepted_and_suggested_answers() {
    let page = made(
        "qa",
        &json!({
            "question": { "name": "How do I block one crawler?", "author": { "name": "Sam" } },
            "answers": [
                { "text": "Add a group for it.", "upvoteCount": "12", "url": "https://example.com/q/1#a1", "author": { "name": "Alex" }, "accepted": true },
                { "text": "Use a meta tag.", "upvoteCount": 0, "author": { "name": "Kim" } },
            ],
        }),
    );
    assert_eq!(page.issues, []);
    let question = &json!(page.json)["mainEntity"];
    assert_eq!(question["answerCount"], 2);
    assert_eq!(question["acceptedAnswer"]["upvoteCount"], 12);
    assert_eq!(
        question["suggestedAnswer"],
        json!([{
            "@type": "Answer",
            "text": "Use a meta tag.",
            "upvoteCount": 0,
            "author": { "@type": "Person", "name": "Kim" },
        }])
    );
    let flawed = made(
        "qa",
        &json!({
            "question": {},
            "answers": [
                { "text": "A", "accepted": true, "url": "/q/1", "author": { "name": "Kim" } },
                { "accepted": true },
            ],
        }),
    );
    assert_eq!(
        problems(&flawed),
        [
            "error:question.name",
            "error:answers[0].url",
            "error:answers[1].text",
            "warning:answers[1].author.name",
            "warning:answers",
            "warning:question.author.name",
        ]
    );
}

#[test]
fn the_script_tag_is_safe_to_paste() {
    let fields = json!({ "items": [{ "question": "Q?", "answer": "</script><!-- x" }] });
    let answered = made("faq", &fields);
    let inner = answered
        .script
        .strip_prefix("<script type=\"application/ld+json\">");
    let inner = inner
        .and_then(|text| text.strip_suffix("</script>"))
        .unwrap();
    assert!(!inner.contains("</"));
    assert!(!inner.contains("<!--"));
    let read: Value = serde_json::from_str(inner).unwrap();
    assert_eq!(read, json!(answered.json));
    assert_eq!(
        json!(made("article", &article()).json)["@type"],
        "BlogPosting"
    );
    let page = made("qa", &json!({ "question": { "name": "Q" } }));
    assert_eq!(json!(page.json)["@type"], "QAPage");
}

#[test]
fn fields_that_are_no_object_and_unknown_kinds_are_refused() {
    let refused = |kind: &str, fields: Value| {
        let refused = structured_data(kind, &fields).unwrap_err();
        refused.to_string()
    };
    for fields in [Value::Null, json!("text"), json!(42), json!(["article"])] {
        assert_eq!(
            refused("article", fields),
            "Send the structured data fields as a JSON object."
        );
    }
    for kind in ["recipe", "constructor"] {
        assert_eq!(
            refused(kind, json!({})),
            "Choose a structured data kind: article, faq or qa."
        );
    }
    let odd = made(
        "qa",
        &json!({ "question": "not an object", "answers": "nope" }),
    );
    assert_eq!(
        problems(&odd),
        [
            "error:question.name",
            "error:answers",
            "warning:question.author.name",
        ]
    );
}
