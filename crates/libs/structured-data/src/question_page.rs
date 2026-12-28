// SPDX-License-Identifier: Apache-2.0
//! A page about one question that people answered.

use serde_json::Value;

use crate::JsonLd;
use crate::checks::Issues;
use crate::fields::{Row, rows, text};

/// The answers of a page. The ones marked as accepted stand apart.
struct Answers {
    accepted: Vec<JsonLd>,
    suggested: Vec<JsonLd>,
}

pub(crate) fn build(fields: &Value, issues: &mut Issues) -> JsonLd {
    let question = &fields["question"];
    let name = text(question, "name");
    if name.is_empty() {
        issues.fail("question.name", "Add the question title.");
    }
    let answers = answers(&fields["answers"], issues);
    let published = text(question, "datePublished");
    issues.check_date("question.datePublished", "The question date", &published);
    let count = answer_count(&text(question, "answerCount"), &answers, issues);
    let author = person(
        &question["author"],
        "question.author",
        "the question",
        issues,
    );
    let entity = JsonLd::typed("Question")
        .with("name", JsonLd::Text(name))
        .with("text", JsonLd::Text(text(question, "text")))
        .with("answerCount", count)
        .with("datePublished", JsonLd::Text(published))
        .with("author", author)
        .with("acceptedAnswer", JsonLd::one_or_list(answers.accepted))
        .with("suggestedAnswer", JsonLd::List(answers.suggested));
    JsonLd::page("QAPage").with("mainEntity", entity)
}

/// What the form says, or how many answers the page has.
fn answer_count(said: &str, answers: &Answers, issues: &mut Issues) -> JsonLd {
    let said = issues.check_count("question.answerCount", "The answer count", said);
    let counted = answers.accepted.len() + answers.suggested.len();
    let counted = u32::try_from(counted).unwrap_or(u32::MAX);
    said.unwrap_or(JsonLd::Count(f64::from(counted)))
}

fn answers(list: &Value, issues: &mut Issues) -> Answers {
    let mut answers = Answers {
        accepted: Vec::new(),
        suggested: Vec::new(),
    };
    for row in rows(list) {
        let answer = answer(row, issues);
        if row.value["accepted"] == true {
            answers.accepted.push(answer);
        } else {
            answers.suggested.push(answer);
        }
    }
    let accepted = answers.accepted.len();
    if accepted == 0 && answers.suggested.is_empty() {
        issues.fail("answers", "Add at least one answer.");
    }
    if accepted > 1 {
        let message = format!(
            "{accepted} answers are marked as accepted. That is allowed, but check that you meant it."
        );
        issues.warn("answers", message);
    }
    answers
}

fn answer(row: Row<'_>, issues: &mut Issues) -> JsonLd {
    let value = row.value;
    let number = row.number();
    let field = format!("answers[{}]", row.index);
    let said = text(value, "text");
    if said.is_empty() {
        issues.fail(
            format!("{field}.text"),
            format!("Answer {number} has no text."),
        );
    }
    let url = text(value, "url");
    issues.check_address(
        format!("{field}.url"),
        &format!("The URL of answer {number}"),
        &url,
    );
    let published = text(value, "datePublished");
    issues.check_date(
        &format!("{field}.datePublished"),
        &format!("The date of answer {number}"),
        &published,
    );
    let votes = issues.check_count(
        &format!("{field}.upvoteCount"),
        &format!("The upvote count of answer {number}"),
        &text(value, "upvoteCount"),
    );
    let author = person(
        &value["author"],
        &format!("{field}.author"),
        &format!("answer {number}"),
        issues,
    );
    JsonLd::typed("Answer")
        .with("text", JsonLd::Text(said))
        .with("upvoteCount", votes)
        .with("datePublished", JsonLd::Text(published))
        .with("url", JsonLd::Text(url))
        .with("author", author)
}

fn person(author: &Value, field: &str, owner: &str, issues: &mut Issues) -> Option<JsonLd> {
    let name = text(author, "name");
    let url = text(author, "url");
    if name.is_empty() {
        issues.warn(
            format!("{field}.name"),
            format!("Add the author name for {owner}."),
        );
    }
    issues.check_address(
        format!("{field}.url"),
        &format!("The author URL for {owner}"),
        &url,
    );
    if name.is_empty() && url.is_empty() {
        return None;
    }
    let person = JsonLd::typed("Person").with("name", JsonLd::Text(name));
    Some(person.with("url", JsonLd::Text(url)))
}
