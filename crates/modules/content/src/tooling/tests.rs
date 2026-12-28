// SPDX-License-Identifier: Apache-2.0
//! The messages and the answers of a mini-tool against the recordings of the old server.

use ever_pinler_golden_cases::{GoldenError, cases, check, check_refusals};
use ever_pinler_projects_api::Project;
use serde::Deserialize;
use serde_json::{Value, json};
use time::OffsetDateTime;
use uuid::Uuid;

use super::messages::{WantedTool, schema};
use super::reply::tool_of;
use crate::settings::Choices;
use crate::tables::article;
use crate::tables::kinds::{ArticleOrigin, ArticleState};

/// What the old server wrote its messages from.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldBrief {
    description: String,
    article: OldArticle,
    project: OldProject,
    avoid: Vec<String>,
    excluded_competitors: Vec<String>,
}

#[derive(Deserialize)]
struct OldArticle {
    title: String,
    markdown: String,
    language: String,
}

#[derive(Deserialize)]
struct OldProject {
    name: String,
    domain: String,
}

fn article_of(old: OldArticle) -> article::Model {
    article::Model {
        id: Uuid::nil(),
        workspace_id: Uuid::nil(),
        project_id: Uuid::nil(),
        headline_id: Uuid::nil(),
        title: old.title,
        slug: "how-to-tip".to_owned(),
        meta_description: String::new(),
        markdown: old.markdown,
        sources: Vec::new(),
        cover: None,
        tool: None,
        language: old.language,
        checks: json!([]),
        state: ArticleState::Draft,
        origin: ArticleOrigin::Manual,
        revision: 1,
        content_hash: String::new(),
        approved_hash: None,
        approved_at: None,
        published_revision: None,
        published_at: None,
        created_at: OffsetDateTime::UNIX_EPOCH,
        updated_at: OffsetDateTime::UNIX_EPOCH,
    }
}

fn messages_of((old,): (OldBrief,)) -> Value {
    let project = Project {
        id: Uuid::nil().into(),
        workspace_id: Uuid::nil().into(),
        name: old.project.name,
        domain: old.project.domain,
        market: "US".to_owned(),
        language: "en".to_owned(),
        created_at: OffsetDateTime::UNIX_EPOCH,
    };
    let choices = Choices {
        avoid: old.avoid,
        excluded_competitors: old.excluded_competitors,
        ..Choices::default()
    };
    let article = article_of(old.article);
    let wanted = WantedTool {
        description: &old.description,
        article: &article,
        project: &project,
        choices: &choices,
    };
    let sent = wanted.request().messages;
    let sent = sent
        .iter()
        .map(|message| json!({ "role": message.role, "content": message.content }));
    sent.collect()
}

#[test]
fn a_model_is_asked_for_a_tool_as_the_old_server_asked() -> Result<(), GoldenError> {
    check(cases!("writing/tool-messages"), messages_of)
}

#[test]
fn the_answer_of_a_model_is_read_as_the_old_server_read_it() -> Result<(), GoldenError> {
    check_refusals(
        cases!("writing/tool-replies"),
        |(reply, asked): (String, Option<u32>)| tool_of(&reply, asked),
    )
}

#[test]
fn a_model_must_answer_with_the_object_of_the_old_server() {
    let recorded = include_str!("../../../../../tests/golden/writing/schemas.json");
    let recorded: Value = serde_json::from_str(recorded).expect("the recording");
    assert_eq!(schema(), recorded["cases"][1]["output"]);
}

#[test]
fn a_tool_past_the_length_limit_is_refused() {
    let answer = |length: usize| {
        let html = "x".repeat(length);
        json!({ "title": "T", "html": html, "height": 300 }).to_string()
    };
    let longest = tool_of(&answer(100_000), None).expect("the longest tool");
    assert_eq!(longest.html.len(), 100_000);
    let refused = tool_of(&answer(100_001), None);
    let sentence =
        "The model returned a mini-tool past 100,000 characters. Ask for a smaller tool.";
    assert_eq!(refused, Err(sentence));
}
