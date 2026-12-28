// SPDX-License-Identifier: Apache-2.0
//! Pinler writes an article with the model a workspace connected: which models there are, what one article uses, the
//! start and the progress. The model counts its tokens on the account of the workspace, so a person sees the most an
//! attempt uses before it starts, with what is left of the month, and one request starts one attempt.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiError, ApiResult, Body, Path, Query, SentKey};
use ever_pinler_jobs::NewJob;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use uuid::Uuid;

use super::headlines::change_of_headline;
use super::{Opened, open};
use crate::attempts::{NewAttempt, latest, of_request, queue};
use crate::headlines::{change, find as find_headline};
use crate::month::Count;
use crate::settings::find as find_settings;
use crate::tables::kinds::HeadlineState;
use crate::tables::{headline, writing_job};
use crate::views::{AttemptView, PriceQuery, PriceView, WriteInput, WriterView};
use crate::writers::{NoWriter, unread, writer, writers};
use crate::writing::messages::Wanted;
use crate::writing::{ANSWER_WAIT, WRITE_ARTICLE};

/// What the demo says instead of asking a model.
pub(super) const NOT_IN_DEMO: &str =
    "The demo does not write with AI. Open your own workspace to use a connected writer.";
/// Why the key of an attempt is no plain text for an agent.
pub(super) const KEY: &str = "A request key is new here. A repeated request with the same one starts nothing and answers the first attempt.";
const PRICE_TOOL: ToolName = ToolName::from_static("price_content_article");

pub(super) fn writers_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_content_writers"))
        .no_outside_text()
        .description("List the writing models Pinler can write articles with, and whether this workspace connected each one with its own key. A person connects a model in the settings of Pinler.")
}

pub(super) fn price_tool() -> ToolNote {
    ToolNote::new(PRICE_TOOL)
        .no_outside_text()
        .description("Read the most that writing the article of a headline uses of the workspace's account at a writing model, and what is left of the metered runs of this month, before write_content_article starts it. It asks no model.")
        .rename(Member::path("id"), "projectId")
}

pub(super) fn write_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("write_content_article"))
        .changes(change_of_headline("Asks a writing model to write the article of this headline. It counts on the account of the workspace there."))
        .description("Ask Pinler to write the article for a scheduled headline with a connected writing model. It spends tokens on the workspace account, so ask the person first. It runs in the background: follow it with get_content_writing. The article arrives as a draft with its checks, ready for the person to review.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
        .rename(Member::header("Idempotency-Key"), "requestKey")
        .differs("requestKey", KEY)
        .priced_by(PRICE_TOOL)
}

pub(super) fn writing_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_content_writing"))
        .description("Read how Pinler is writing a headline: queued, running, done with the id of the draft, or failed with the reason and the headline back in the queue.")
        .rename(Member::path("id"), "projectId")
}

impl From<NoWriter> for ApiError {
    fn from(why: NoWriter) -> Self {
        match why {
            NoWriter::Refused(problem) => problem.into(),
            NoWriter::Unread(log) => Self::from(unread()).log(log),
            NoWriter::Failed(log) => Self::internal(log),
        }
    }
}

/// List the writing models a workspace can connect
///
/// Each model says whether this workspace connected it. Its key is set, changed or removed through the provider settings
/// of the same id.
#[utoipa::path(
    get,
    path = "/v1/writers",
    operation_id = "listContentWriters",
    tag = "Content",
    responses((status = 200, description = "Successful response.", body = Vec<WriterView>))
)]
pub(super) async fn list_content_writers(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
) -> ApiResult<Json<Vec<WriterView>>> {
    let found = writers(&cx, &TenantScope::of(&caller)).await?;
    Ok(Json(found.into_iter().map(WriterView::from).collect()))
}

/// Read what writing the article of a headline uses
///
/// The most one attempt uses of the workspace's own account at the model, where the text goes, and the metered runs of the
/// month it counts in. It asks no model.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/headlines/{headlineId}/writing/price",
    operation_id = "priceContentArticle",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("headlineId" = Uuid, Path, description = "The headline."),
        PriceQuery,
    ),
    responses((status = 200, description = "Successful response.", body = PriceView))
)]
pub(super) async fn price_content_article(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, headline)): Path<(Uuid, Uuid)>,
    Query(asked): Query<PriceQuery>,
) -> ApiResult<Json<PriceView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let settings = find_settings(&txn, project.id).await?;
    let headline = headline_of(&txn, project.id, headline).await?;
    txn.rollback().await?;
    let (scope, call) = (TenantScope::of(&caller), cx.call(&caller.workspace));
    let writer = writer(&cx, &scope, &call, project.id, &asked.writer_id).await?;
    let described = writer.model.describe(&call).await?;
    let count = Count::of(&cx, &scope, &call, &described.data).await?;
    let wanted = Wanted {
        headline: &headline,
        project: &project,
        choices: &settings.choices,
        links: &[],
    };
    let request = wanted.request();
    Ok(Json(PriceView::of(
        asked.writer_id,
        described,
        &request,
        writer.most_usd(&request),
        ANSWER_WAIT.whole_seconds().unsigned_abs(),
        count.month().await?,
    )))
}

/// Ask Pinler to write the article for a scheduled headline
///
/// Queues the article with a writing model the workspace connected with its own key. The headline moves to writing, and
/// the article arrives as a draft written by Pinler, checked like any other. Asking again while it is being written
/// returns the same job. A failed attempt hands the headline back to the queue. An attempt counts as one metered run of the
/// month, however it ends, and does not start when the limit of the operator would be passed.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/content/headlines/{headlineId}/write",
    operation_id = "writeContentArticle",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("headlineId" = Uuid, Path, description = "The headline."),
        (
            "Idempotency-Key" = Option<String>,
            Header,
            description = "A key made with the price. Reuse it to read the attempt a repeated request started.",
            min_length = 1,
            max_length = 160,
            pattern = "^[A-Za-z0-9_:.\\-]+$",
            nullable = false,
        ),
    ),
    request_body = WriteInput,
    responses((status = 202, description = "The queued writing job.", body = AttemptView))
)]
pub(super) async fn write_content_article(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    SentKey(key): SentKey,
    Path((id, headline)): Path<(Uuid, Uuid)>,
    Body(input): Body<WriteInput>,
) -> ApiResult<(StatusCode, Json<AttemptView>)> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let attempt = NewAttempt {
        id: cx.ids().next(),
        request: key,
        writer: input.writer_id,
    };
    // A repeated request reads its attempt, also when the model was disconnected since.
    let row = headline_of(&txn, project.id, headline).await?;
    let answered = answered_before(&txn, &row, &attempt).await?;
    txn.rollback().await?;
    if let Some(answered) = answered {
        return Ok((StatusCode::ACCEPTED, Json(answered.into())));
    }
    let scope = TenantScope::of(&caller);
    let call = cx.call(&caller.workspace);
    let writer = writer(&cx, &scope, &call, project.id, &attempt.writer).await?;
    let described = writer.model.describe(&call).await?;
    let count = Count::of(&cx, &scope, &call, &described.data).await?;
    let started = start(&cx, &scope, project.id, headline, attempt, &count).await?;
    Ok((StatusCode::ACCEPTED, Json(started.into())))
}

/// Starts one attempt. A request that was answered before, and a headline at work, get the attempt that is there.
async fn start(
    cx: &ModuleContext,
    scope: &TenantScope,
    project: ProjectId,
    headline: Uuid,
    attempt: NewAttempt,
    count: &Count,
) -> ApiResult<writing_job::Model> {
    let txn = cx.txn(scope).await?;
    let row = headline_of(&txn, project, headline).await?;
    if let Some(running) = there_already(&txn, &row, &attempt).await? {
        txn.rollback().await?;
        return Ok(running);
    }
    if row.state != HeadlineState::Scheduled {
        let state = row.state.name();
        let sentence = format!("Only a scheduled headline can be written. This one is {state}.");
        return Err(Problem::conflict("headline_not_scheduled", sentence).into());
    }
    let writing = headline::ActiveModel {
        state: Set(HeadlineState::Writing),
        ..Default::default()
    };
    if change(&txn, &row, writing, cx.now()).await?.is_err() {
        // Another request was faster. Its attempt is the answer, or the headline changed in another way.
        let row = headline_of(&txn, project, headline).await?;
        let running = there_already(&txn, &row, &attempt).await?;
        txn.rollback().await?;
        return running.ok_or_else(|| changed_meanwhile().into());
    }
    count.reserve(&txn).await?;
    let queued = queue(&txn, &row, attempt, cx.now()).await?;
    let job = NewJob::about(WRITE_ARTICLE, queued.id);
    cx.jobs().add(&txn, job).await?;
    txn.commit().await?;
    Ok(queued)
}

/// The attempt this request started before.
async fn answered_before(
    txn: &TenantTxn,
    row: &headline::Model,
    asked: &NewAttempt,
) -> ApiResult<Option<writing_job::Model>> {
    let Some(request) = &asked.request else {
        return Ok(None);
    };
    let answered = of_request(txn, row.id, request).await?;
    let is_another = |answered: &writing_job::Model| answered.writer_id != asked.writer;
    if answered.as_ref().is_some_and(is_another) {
        return Err(taken_key().into());
    }
    Ok(answered)
}

/// The attempt this request started before, or the one at work.
async fn there_already(
    txn: &TenantTxn,
    row: &headline::Model,
    asked: &NewAttempt,
) -> ApiResult<Option<writing_job::Model>> {
    let answered = answered_before(txn, row, asked).await?;
    if answered.is_some() || row.state != HeadlineState::Writing {
        return Ok(answered);
    }
    Ok(latest(txn, row.id).await?)
}

/// Read how Pinler's writing of this headline is going
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/headlines/{headlineId}/writing",
    operation_id = "getContentWriting",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("headlineId" = Uuid, Path, description = "The headline."),
    ),
    responses((status = 200, description = "Successful response.", body = AttemptView))
)]
pub(super) async fn get_content_writing(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, headline)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<AttemptView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = find_headline(&txn, project.id, headline).await?;
    let attempt = match row {
        Some(row) => latest(&txn, row.id).await?,
        None => None,
    };
    txn.rollback().await?;
    let never = || Problem::not_found("Pinler was not asked to write this headline.");
    let attempt = attempt.ok_or_else(never)?;
    Ok(Json(attempt.into()))
}

async fn headline_of(txn: &TenantTxn, project: ProjectId, id: Uuid) -> ApiResult<headline::Model> {
    let row = find_headline(txn, project, id).await?;
    let row = row.ok_or_else(|| Problem::not_found("Headline was not found."))?;
    Ok(row)
}

/// The refusal of a key that started something else.
pub(super) fn taken_key() -> Problem {
    let sentence = "This idempotency key belongs to another request.";
    Problem::conflict("request_key_taken", sentence)
}

fn changed_meanwhile() -> Problem {
    Problem::conflict(
        "headline_changed",
        "The headline changed meanwhile. Read it again.",
    )
}
