// SPDX-License-Identifier: Apache-2.0
//! The mini-tool of an article: set by a person or an agent, written by a model the workspace connected, or removed.
//! Each change is a new version, so a person approves the article again.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, X_CONTENT_TYPE_OPTIONS,
};
use axum::response::{IntoResponse, Response};
use ever_pinler_article_output::{TOOL_POLICY, Tool};
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, Body, Path, Query, SentKey};
use ever_pinler_jobs::NewJob;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use uuid::Uuid;

use super::REVISION;
use super::articles::{Found, answer, change_of_article, found, read_as, save_as, version_before};
use super::writing::{KEY, taken_key};
use crate::drafts::Draft;
use crate::month::Count;
use crate::settings::find as find_settings;
use crate::tables::kinds::{ArticleOrigin, AttemptState};
use crate::tool_attempts::{NewToolAttempt, latest, of_request, queue};
use crate::tooling::messages::WantedTool;
use crate::tooling::{ANSWER_WAIT, USUAL_HEIGHT, WRITE_TOOL};
use crate::views::{
    ArticleChangeView, PriceView, RevisionQuery, ToolInput, ToolPriceQuery, ToolWritingView,
    WriteToolInput,
};
use crate::writers::writer;

const PRICE_TOOL: ToolName = ToolName::from_static("price_article_tool");
/// Why the preview of a mini-tool is no tool of an agent.
pub(super) const IN_A_FRAME: &str = "The web app shows it in a frame, for a person to try the mini-tool. An agent reads the same page as toolPage with get_content_article.";
const NOT_SHOWN: &str =
    "The article has no mini-tool to show. One with a check marked to fix runs once it is fixed.";
const BUSY: &str = "Pinler is already writing a mini-tool for this article. Read the article to follow it, and ask again once it is done or failed.";

fn note(name: ToolName) -> ToolNote {
    ToolNote::new(name).rename(Member::path("id"), "projectId")
}

pub(super) fn set_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    let words = "Puts a mini-tool on this article, which then waits for a new approval.";
    note(ToolName::from_static("set_article_tool"))
        .changes(change_of_article(words).shows("Mini-tool until now", "toolTitle"))
        .undone_by(version_before())
        .description("Set a mini-tool on an article: a small calculator, generator or checker the published page shows after the opening paragraph. Write only what goes inside <body>, with the styles and script inline. It runs in a sandboxed frame with no network, no outside files, no forms, no dialogs and no browser storage, so it works only with what the visitor enters. Give the revision you read. The answer has the checks; a new tool is a new version, so the person approves the article again.")
        .hints(hints.open_world(false))
        .constant(Member::body("origin"), "agent")
        .trim(&["title"])
        .differs("revision", REVISION)
        .differs("height", "The default stands in the schema now; without it a mini-tool is 480 pixels high as before.")
}

pub(super) fn remove_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(true).idempotent(true);
    let words = "Takes the mini-tool off this article, which then waits for a new approval.";
    note(ToolName::from_static("remove_article_tool"))
        .changes(change_of_article(words).shows("Mini-tool until now", "toolTitle"))
        .undone_by(version_before())
        .description("Remove the mini-tool of an article. Give the revision you read. Removing it is a new version, so the person approves the article again.")
        .hints(hints.open_world(false))
        .differs("revision", REVISION)
}

pub(super) fn price_tool() -> ToolNote {
    note(PRICE_TOOL)
        .description("Read the most that writing the mini-tool of an article uses of the workspace's account at a writing model, and what is left of the metered runs of this month, before write_article_tool starts it. It asks no model.")
        .hints(ToolHints::reads())
}

pub(super) fn write_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    let words = "Asks the connected model for a mini-tool for this article, on the account of the workspace.";
    note(ToolName::from_static("write_article_tool"))
        .changes(change_of_article(words).shows("Mini-tool until now", "toolTitle"))
        .description("Ask Pinler to write the mini-tool of an article from a one-line description, with a writing model the workspace connected (list_content_writers). It spends tokens on the workspace's model account, so ask the person first. It runs in the background: read the article with get_content_article until toolWriting is done or failed. The tool passes the same checks as set_article_tool: one with a check marked to fix is not saved and the failure lists those checks, and a saved tool is a new version, so the person approves the article again.")
        .hints(hints.open_world(true))
        .trim(&["description"])
        .rename(Member::header("Idempotency-Key"), "requestKey")
        .differs("requestKey", KEY)
        .priced_by(PRICE_TOOL)
}

/// Set the mini-tool of an article
///
/// A mini-tool is a small calculator, generator or checker the published page shows after the opening paragraph. Give
/// only what goes inside <body>, with its own styles and script. It runs in a sandboxed frame with no network, no
/// outside files, no forms and no access to the site, and its checks say what would not work there. The revision sent
/// must be the current one. A new tool is a new version and returns the article to draft, so it needs a new approval.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/content/articles/{articleId}/tool",
    operation_id = "setContentArticleTool",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("articleId" = Uuid, Path, description = "The article."),
    ),
    request_body = ToolInput,
    responses((status = 200, description = "Successful response.", body = ArticleChangeView))
)]
pub(super) async fn set_content_article_tool(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, article)): Path<(Uuid, Uuid)>,
    Body(input): Body<ToolInput>,
) -> ApiResult<Json<ArticleChangeView>> {
    let tool = Tool {
        title: input.title,
        html: input.html,
        height: input.height.unwrap_or(USUAL_HEIGHT),
    };
    let found = found(&cx, &caller, id, article).await?;
    let origin = input.origin.unwrap_or_default().into();
    change(&cx, found, input.revision, Some(tool), origin).await
}

/// Remove the mini-tool of an article
///
/// The revision sent must be the current one. Removing the tool is a new version and returns the article to draft. An
/// article without a tool stays as it is.
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/content/articles/{articleId}/tool",
    operation_id = "removeContentArticleTool",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("articleId" = Uuid, Path, description = "The article."),
        RevisionQuery,
    ),
    responses((status = 200, description = "Successful response.", body = ArticleChangeView))
)]
pub(super) async fn remove_content_article_tool(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, article)): Path<(Uuid, Uuid)>,
    Query(asked): Query<RevisionQuery>,
) -> ApiResult<Json<ArticleChangeView>> {
    let found = found(&cx, &caller, id, article).await?;
    change(&cx, found, asked.revision, None, ArticleOrigin::Manual).await
}

/// Keeps the article with this tool, or without one.
async fn change(
    cx: &ModuleContext,
    found: Found,
    revision: i32,
    tool: Option<Tool>,
    origin: ArticleOrigin,
) -> ApiResult<Json<ArticleChangeView>> {
    read_as(&found.row, revision)?;
    let mut draft = Draft::of_article(&found.row)?;
    draft.tool = tool;
    save_as(cx, found, draft, origin).await
}

/// Open the page the mini-tool of an article runs in
///
/// What the published page holds in its frame, for a preview at an address of its own: a page that allows only its own
/// scripts cannot run the tool from a text. The answer runs the tool cut off from this site, in a frame and opened by
/// itself, and lets it reach no network. Not found without a mini-tool, and for one with a check marked to fix. The
/// revision asked for must be the current one, so a person tries the version they read.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/articles/{articleId}/tool/page",
    operation_id = "getContentArticleToolPage",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("articleId" = Uuid, Path, description = "The article."),
        RevisionQuery,
    ),
    responses((status = 200, description = "The page.", content_type = "text/html", body = String))
)]
pub(super) async fn get_content_article_tool_page(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, article)): Path<(Uuid, Uuid)>,
    Query(asked): Query<RevisionQuery>,
) -> ApiResult<Response> {
    let found = found(&cx, &caller, id, article).await?;
    read_as(&found.row, asked.revision)?;
    let Json(article) = answer(found.txn, found.project.id, found.row).await?;
    let page = article.running_tool();
    let page = page.ok_or_else(|| Problem::not_found(NOT_SHOWN))?;
    // The page says its policy itself as well. Only a header can cut it off from this site when it is opened by itself.
    let policy = format!("{TOOL_POLICY}; sandbox allow-scripts; frame-ancestors 'self'");
    let headers = [
        (CONTENT_TYPE, "text/html; charset=utf-8"),
        (CACHE_CONTROL, "private, no-store"),
        (CONTENT_SECURITY_POLICY, policy.as_str()),
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    Ok((headers, page).into_response())
}

/// Read what writing the mini-tool of an article uses
///
/// The most one attempt uses of the workspace's own account at the model, where the text goes, and the metered runs of the
/// month it counts in. It asks no model.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/articles/{articleId}/tool/price",
    operation_id = "priceContentArticleTool",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("articleId" = Uuid, Path, description = "The article."),
        ToolPriceQuery,
    ),
    responses((status = 200, description = "Successful response.", body = PriceView))
)]
pub(super) async fn price_content_article_tool(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, article)): Path<(Uuid, Uuid)>,
    Query(asked): Query<ToolPriceQuery>,
) -> ApiResult<Json<PriceView>> {
    let Found { txn, project, row } = found(&cx, &caller, id, article).await?;
    let settings = find_settings(&txn, project.id).await?;
    txn.rollback().await?;
    let (scope, call) = (TenantScope::of(&caller), cx.call(&caller.workspace));
    let writer = writer(&cx, &scope, &call, project.id, &asked.writer_id).await?;
    let described = writer.model.describe(&call).await?;
    let count = Count::of(&cx, &scope, &call, &described.data).await?;
    let wanted = WantedTool {
        description: &asked.description,
        article: &row,
        project: &project,
        choices: &settings.choices,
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

/// Ask Pinler to write the mini-tool of an article
///
/// Queues a mini-tool written from a one-line description with a writing model the workspace connected with its own key,
/// so it spends tokens on that account. Follow it in toolWriting when reading the article. The tool goes through the same
/// checks as one set by hand: a tool with a check marked to fix is not saved and the job fails with those checks, and a
/// saved tool is a new version that returns the article to draft, so it needs a new approval. Refused while a mini-tool
/// is being written for the article, and when the model is not connected. An attempt counts as one metered run of the
/// month, however it ends, and does not start when the limit of the operator would be passed.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/content/articles/{articleId}/tool/write",
    operation_id = "writeContentArticleTool",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("articleId" = Uuid, Path, description = "The article."),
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
    request_body = WriteToolInput,
    responses((status = 202, description = "The queued writing job.", body = ToolWritingView))
)]
pub(super) async fn write_content_article_tool(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    SentKey(key): SentKey,
    Path((id, article)): Path<(Uuid, Uuid)>,
    Body(input): Body<WriteToolInput>,
) -> ApiResult<(StatusCode, Json<ToolWritingView>)> {
    let started = start(&cx, &caller, (id, article), key, input).await?;
    Ok((StatusCode::ACCEPTED, Json(started)))
}

/// Starts one attempt. A request that was answered before gets its attempt again.
async fn start(
    cx: &ModuleContext,
    caller: &Principal,
    (id, article): (Uuid, Uuid),
    request: Option<String>,
    input: WriteToolInput,
) -> ApiResult<ToolWritingView> {
    let Found { txn, project, row } = found(cx, caller, id, article).await?;
    // A repeated request reads its attempt, also when the model was disconnected since.
    let answered = answered_before(&txn, row.id, request.as_deref(), &input).await?;
    txn.rollback().await?;
    if let Some(answered) = answered {
        return Ok(answered);
    }
    let (scope, call) = (TenantScope::of(caller), cx.call(&caller.workspace));
    let writer = writer(cx, &scope, &call, project.id, &input.writer_id).await?;
    let described = writer.model.describe(&call).await?;
    let count = Count::of(cx, &scope, &call, &described.data).await?;
    let Found { txn, row, .. } = found(cx, caller, id, article).await?;
    if let Some(answered) = answered_before(&txn, row.id, request.as_deref(), &input).await? {
        txn.rollback().await?;
        return Ok(answered);
    }
    let busy = || Problem::conflict("tool_being_written", BUSY);
    let last = latest(&txn, row.id).await?;
    let is_at_work =
        |state: AttemptState| matches!(state, AttemptState::Queued | AttemptState::Running);
    if last.is_some_and(|last| is_at_work(last.state)) {
        return Err(busy().into());
    }
    let attempt = NewToolAttempt {
        id: cx.ids().next(),
        request,
        writer: input.writer_id,
        description: input.description,
        height: input.height,
    };
    count.reserve(&txn).await?;
    let queued = queue(&txn, &row, attempt, cx.now()).await?;
    let queued = queued.ok_or_else(busy)?;
    cx.jobs()
        .add(&txn, NewJob::about(WRITE_TOOL, queued.id))
        .await?;
    txn.commit().await?;
    Ok(ToolWritingView::of(queued)?)
}

/// The attempt this request started before.
async fn answered_before(
    txn: &TenantTxn,
    article: Uuid,
    request: Option<&str>,
    input: &WriteToolInput,
) -> ApiResult<Option<ToolWritingView>> {
    let Some(request) = request else {
        return Ok(None);
    };
    let Some(answered) = of_request(txn, article, request).await? else {
        return Ok(None);
    };
    let asked = (&input.writer_id, &input.description, input.height);
    if asked != (&answered.writer_id, &answered.description, answered.height) {
        return Err(taken_key().into());
    }
    Ok(Some(ToolWritingView::of(answered)?))
}
