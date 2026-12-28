// SPDX-License-Identifier: Apache-2.0
//! The export of a project's answers: a file with one JSON object for each answer, a page at a time. A line has the
//! form of the contract of stored answers, so a plugin for such files reads them back.

use axum::Json;
use axum::extract::State;
use ever_pinler_answer_engine_api::{EngineAnswer, Link, Market, ProductCard, Searches, Sponsored};
use ever_pinler_answer_history_api::StoredAnswer;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use sea_orm::ActiveEnum;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{Opened, open};
use crate::store::deletions::running;
use crate::store::export::{Place, Whole, page_after};
use crate::tables::kinds::{CompanyKind, ExtraKind};

/// The answers of a page when the caller does not say.
const USUAL: u64 = 100;
const MOST: u64 = 500;
const BAD_CURSOR: &str = "Give the cursor exactly as the page before gave it.";
const BAD_LIMIT: &str = "A page holds 1 to 500 answers.";
const BEING_DELETED: &str =
    "The answers of this project are being deleted, so no whole export is left.";

/// Which page.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ExportQuery {
    /// `next` of the page before; the first page when empty.
    #[serde(default)]
    pub(crate) cursor: Option<String>,
    /// The most answers of the page, 1 to 500; 100 when empty.
    #[serde(default)]
    pub(crate) limit: Option<u64>,
}

/// A page of the export.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExportView {
    /// The next lines of the file, the earliest asked first. Each is one JSON object: an answer with its engine, prompt,
    /// market, times, text, links, searches, sponsored blocks and product cards, and the verdict on each company.
    pub(crate) lines: Vec<String>,
    /// Where the next page starts; empty after the last one.
    pub(crate) next: Option<String>,
}

/// One line of the file. What stands beside the verdicts is what a source of stored answers gives.
#[derive(Serialize)]
struct Line {
    project: Uuid,
    #[serde(flatten)]
    answer: StoredAnswer,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    verdicts: Vec<Ruled>,
}

/// What an answer does with one company.
#[derive(Serialize)]
struct Ruled {
    company: String,
    own: bool,
    state: String,
    recommended: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    tone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    position: Option<i32>,
    judge: String,
}

fn line_of(whole: Whole) -> Line {
    let Whole { answer, engine, .. } = whole;
    let ruled = whole.verdicts.into_iter().map(|(company, verdict)| Ruled {
        company: company.name,
        own: company.kind == CompanyKind::Brand,
        state: verdict.state.to_value(),
        recommended: verdict.recommended,
        tone: verdict.tone.map(|tone| tone.to_value()),
        position: verdict.position,
        judge: verdict.judge_version,
    });
    let (products, sponsored): (Vec<_>, Vec<_>) = whole
        .extras
        .into_iter()
        .partition(|extra| extra.kind == ExtraKind::Product);
    let links = whole.citations.into_iter().map(|link| Link {
        url: link.url_as_returned,
        title: link.title,
    });
    let queries = whole.searches.into_iter().map(|search| search.query);
    let given = EngineAnswer {
        text: answer.text,
        format: answer.format.into(),
        links: links.collect(),
        searches: Searches {
            state: answer.searches_state.into(),
            queries: queries.collect(),
        },
        sponsored: sponsored
            .into_iter()
            .map(|extra| Sponsored {
                title: extra.title,
                url: extra.url,
                text: None,
            })
            .collect(),
        products: products
            .into_iter()
            .map(|extra| ProductCard {
                title: extra.title,
                url: extra.url,
                price: extra.price,
                seller: None,
            })
            .collect(),
        model_version: answer.model_version,
        refused: answer.refused,
        reported_cost_micros: answer
            .reported_cost
            .and_then(|cost| u64::try_from(cost).ok()),
        default_place: false,
    };
    Line {
        project: answer.project_id,
        verdicts: ruled.collect(),
        answer: StoredAnswer {
            source_id: answer.id.to_string(),
            engine: engine.engine_key,
            kind: engine.kind.into(),
            prompt: whole.prompt,
            market: Market {
                country: answer.country,
                language: answer.language,
            },
            asked_at: answer.asked_at,
            received_at: answer.received_at,
            answer: given,
        },
    }
}

/// A place as a cursor: the microseconds of its time, and its id.
fn cursor_of((asked_at, id): Place) -> String {
    format!("{}.{id}", asked_at.unix_timestamp_nanos() / 1000)
}

fn place_of(cursor: &str) -> Option<Place> {
    let (micros, id) = cursor.split_once('.')?;
    let nanos = micros.parse::<i128>().ok()?.checked_mul(1000)?;
    let asked_at = OffsetDateTime::from_unix_timestamp_nanos(nanos).ok()?;
    Some((asked_at, id.parse().ok()?))
}

pub(crate) fn export_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("export_visibility_answers"))
        .description("Export the stored answers of a project page by page, the earliest asked first: each line is one JSON object with the engine, prompt, market, times, the full text, links, searches, and the verdict on each company.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// Export the answers of a project
///
/// A page of a file with one JSON object for each answer. Join the lines of every page, in order, for the whole file.
/// While the answers are deleted there is no whole file, and the answer is 409.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/export",
    operation_id = "exportVisibilityAnswers",
    params(("id" = Uuid, Path, description = "The project."), ExportQuery),
    responses(
        (status = 200, description = "The next lines of the file.", body = ExportView),
        (status = 409, description = "The answers are being deleted."),
        (status = 422, description = "The cursor or the limit is not one.")
    )
)]
pub(crate) async fn export_visibility_answers(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<ExportQuery>,
) -> ApiResult<Json<ExportView>> {
    let after = match query.cursor.as_deref() {
        Some(cursor) => {
            Some(place_of(cursor).ok_or_else(|| Problem::new(422, "invalid_cursor", BAD_CURSOR))?)
        }
        None => None,
    };
    let limit = query.limit.unwrap_or(USUAL);
    if !(1..=MOST).contains(&limit) {
        return Err(Problem::new(422, "invalid_limit", BAD_LIMIT).into());
    }
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    if running(&txn, project).await?.is_some() {
        return Err(Problem::conflict("deletion_runs", BEING_DELETED).into());
    }
    let found = page_after(&txn, project, after, limit).await?;
    let full = u64::try_from(found.len()).is_ok_and(|count| count == limit);
    let last = found
        .last()
        .map(|whole| (whole.answer.asked_at, whole.answer.id));
    let mut lines = Vec::with_capacity(found.len());
    for whole in found {
        let line = serde_json::to_string(&line_of(whole));
        lines.push(line.map_err(|_| Problem::internal())?);
    }
    let next = if full { last.map(cursor_of) } else { None };
    Ok(Json(ExportView { lines, next }))
}
