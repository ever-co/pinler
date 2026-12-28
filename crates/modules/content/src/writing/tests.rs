// SPDX-License-Identifier: Apache-2.0
//! The messages and the answers of an article against the recordings of the old server.

use ever_pinler_golden_cases::{GoldenError, cases, check, check_refusals};
use ever_pinler_model_api::Message;
use ever_pinler_projects_api::Project;
use ever_pinler_text_rules::length::utf16_units;
use serde::Deserialize;
use serde_json::{Value, json};
use time::OffsetDateTime;
use uuid::Uuid;

use super::messages::{SiteLink, Wanted, schema};
use super::reply::article_of;
use crate::settings::Choices;
use crate::tables::headline;
use crate::tables::kinds::{HeadlineOrigin, HeadlineState};

/// What the old server wrote its messages from.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OldBrief {
    headline: OldHeadline,
    project: OldProject,
    language: String,
    audience: String,
    cover: Vec<String>,
    avoid: Vec<String>,
    excluded_competitors: Vec<String>,
    #[serde(default)]
    internal_links: Vec<OldLink>,
}

#[derive(Deserialize)]
struct OldHeadline {
    headline: String,
    keyword: Option<String>,
    brief: Option<String>,
    evidence: Option<OldEvidence>,
}

#[derive(Deserialize)]
struct OldEvidence {
    volume: Option<f64>,
    difficulty: Option<f64>,
    intent: Option<String>,
}

#[derive(Deserialize)]
struct OldProject {
    name: String,
    domain: String,
    market: String,
}

#[derive(Deserialize)]
struct OldLink {
    url: String,
    title: Option<String>,
}

fn headline_of(old: OldHeadline) -> headline::Model {
    let (volume, difficulty, intent) = old.evidence.map_or((None, None, None), |found| {
        (found.volume, found.difficulty, found.intent)
    });
    headline::Model {
        id: Uuid::nil(),
        workspace_id: Uuid::nil(),
        project_id: Uuid::nil(),
        headline: old.headline,
        slug: "how-to-cut-no-shows".to_owned(),
        text_key: String::new(),
        brief: old.brief,
        keyword: old.keyword,
        origin: HeadlineOrigin::Added,
        state: HeadlineState::Writing,
        prioritized: false,
        scheduled_at: None,
        decided_at: None,
        evidence_run_id: None,
        evidence_kind: None,
        evidence_keyword: None,
        volume,
        difficulty,
        intent,
        competitor: None,
        competitor_position: None,
        score: None,
        source_kind: None,
        source_url: None,
        source_title: None,
        source_publisher: None,
        source_published_at: None,
        source_run_id: None,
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
        market: old.project.market,
        language: "en".to_owned(),
        created_at: OffsetDateTime::UNIX_EPOCH,
    };
    let choices = Choices {
        audience: old.audience,
        cover: old.cover,
        avoid: old.avoid,
        excluded_competitors: old.excluded_competitors,
        language: Some(old.language),
        ..Choices::default()
    };
    let links = old.internal_links.into_iter().map(|link| SiteLink {
        url: link.url,
        title: link.title,
    });
    let links: Vec<SiteLink> = links.collect();
    let headline = headline_of(old.headline);
    let wanted = Wanted {
        headline: &headline,
        project: &project,
        choices: &choices,
        links: &links,
    };
    let sent = wanted.request().messages;
    let sent: Vec<Value> = sent.iter().map(as_the_old_one).collect();
    json!(sent)
}

fn as_the_old_one(message: &Message) -> Value {
    json!({ "role": message.role, "content": message.content })
}

#[test]
fn a_model_is_asked_for_an_article_as_the_old_server_asked() -> Result<(), GoldenError> {
    check(cases!("writing/article-messages"), messages_of)
}

#[test]
fn the_answer_of_a_model_is_read_as_the_old_server_read_it() -> Result<(), GoldenError> {
    check_refusals(cases!("writing/article-replies"), |(reply,): (String,)| {
        article_of(&reply).map(|written| {
            json!({
                "title": written.title,
                "metaDescription": written.meta_description,
                "markdown": written.markdown,
            })
        })
    })
}

#[test]
fn a_model_must_answer_with_the_object_of_the_old_server() {
    let recorded = include_str!("../../../../../tests/golden/writing/schemas.json");
    let recorded: Value = serde_json::from_str(recorded).expect("the recording");
    assert_eq!(schema(), recorded["cases"][0]["output"]);
}

#[test]
fn an_article_past_the_length_limit_is_refused() {
    let answer = |length: usize| {
        let markdown = "x".repeat(length);
        json!({ "title": "T", "metaDescription": "m", "markdown": markdown }).to_string()
    };
    let longest = article_of(&answer(200_000)).expect("the longest article");
    assert_eq!(utf16_units(&longest.markdown), 200_000);
    let refused = article_of(&answer(200_001));
    let sentence = "The model returned an article past the length limit.";
    assert_eq!(refused, Err(sentence));
}
