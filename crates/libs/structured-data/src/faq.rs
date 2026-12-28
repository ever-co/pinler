// SPDX-License-Identifier: Apache-2.0
//! A page of questions with their answers.

use std::collections::HashMap;
use std::sync::LazyLock;

use ever_pinler_text_rules::characters::is_space;
use regex::Regex;
use serde_json::Value;

use crate::JsonLd;
use crate::checks::Issues;
use crate::fields::{Row, rows, text};

/// The tags search engines show in an answer.
const ALLOWED_TAGS: [&str; 17] = [
    "a", "b", "br", "div", "em", "h1", "h2", "h3", "h4", "h5", "h6", "i", "li", "ol", "p",
    "strong", "ul",
];

#[expect(clippy::expect_used, reason = "a pattern written in the code")]
static TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"</?([a-zA-Z][a-zA-Z0-9-]*)(?-u:\b)[^<>]*>").expect("a pattern"));

pub(crate) fn build(fields: &Value, issues: &mut Issues) -> JsonLd {
    let mut questions = Vec::new();
    let mut first_numbers = HashMap::new();
    for row in rows(&fields["items"]) {
        questions.push(question(row, issues));
        check_repeated(row, &mut first_numbers, issues);
        check_tags(row, issues);
    }
    if questions.is_empty() {
        issues.fail("items", "Add at least one question with its answer.");
    }
    JsonLd::page("FAQPage").with("mainEntity", JsonLd::List(questions))
}

fn question(row: Row<'_>, issues: &mut Issues) -> JsonLd {
    let Row { value, index } = row;
    let number = row.number();
    let question = text(value, "question");
    let answer = text(value, "answer");
    if question.is_empty() {
        issues.fail(
            format!("items[{index}].question"),
            format!("Question {number} is empty. Write it or remove the row."),
        );
    }
    if answer.is_empty() {
        issues.fail(
            format!("items[{index}].answer"),
            format!("The answer to question {number} is empty. Write it or remove the row."),
        );
    }
    let accepted = JsonLd::typed("Answer").with("text", JsonLd::text(&*answer));
    JsonLd::typed("Question")
        .with("name", JsonLd::Text(question))
        .with("acceptedAnswer", (!answer.is_empty()).then_some(accepted))
}

fn check_repeated(row: Row<'_>, first_numbers: &mut HashMap<String, usize>, issues: &mut Issues) {
    let question = text(row.value, "question").to_lowercase();
    let words: Vec<&str> = question
        .split(is_space)
        .filter(|word| !word.is_empty())
        .collect();
    if words.is_empty() {
        return;
    }
    let number = row.number();
    let first = *first_numbers.entry(words.join(" ")).or_insert(number);
    if first != number {
        issues.warn(
            format!("items[{}].question", row.index),
            format!("Question {number} repeats question {first}. Remove or merge the copy."),
        );
    }
}

fn check_tags(row: Row<'_>, issues: &mut Issues) {
    let answer = text(row.value, "answer");
    let tags = refused_tags(&answer);
    if tags.is_empty() {
        return;
    }
    let named: Vec<String> = tags.iter().map(|tag| format!("<{tag}>")).collect();
    let message = format!(
        "The answer to question {} uses {}. Answers may contain only basic HTML: a, b, br, div, em, h1-h6, i, li, ol, p, strong and ul. Remove the other tags.",
        row.number(),
        named.join(", ")
    );
    issues.warn(format!("items[{}].answer", row.index), message);
}

/// Each refused tag once, in the order they come.
fn refused_tags(html: &str) -> Vec<String> {
    let mut refused = Vec::new();
    for tag in TAG.captures_iter(html) {
        let name = tag[1].to_ascii_lowercase();
        let is_new = !ALLOWED_TAGS.contains(&name.as_str()) && !refused.contains(&name);
        if is_new {
            refused.push(name);
        }
    }
    refused
}
