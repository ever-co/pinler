// SPDX-License-Identifier: Apache-2.0
//! The watchlist: keywords, buyer questions, pages, domains and other checks a project keeps, each with the run that
//! measures it, listed, and run now like a run started by hand.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Body, Paging, Path, Query, SentKey};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_research_api::UNKNOWN_OPERATION;
use uuid::Uuid;

use super::runs::start;
use super::{Opened, open};
use crate::supplier::{Asked, Supplier};
use crate::views::{RunView, WatchItemView, WatchRequest};
use crate::watches::{self, NewWatch};

/// The sentence of a check the project does not keep.
const NOT_FOUND: &str = "Watchlist item was not found.";

/// Save a check to the watchlist
///
/// Keeps a keyword, buyer question, page, domain or custom check with the run that measures it, to run or schedule
/// again.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/watchlist",
    operation_id = "saveWatch",
    tag = "Watchlist",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = WatchRequest,
    responses((status = 201, description = "The saved check.", body = WatchItemView))
)]
pub(crate) async fn save_watch(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(request): Body<WatchRequest>,
) -> ApiResult<(StatusCode, Json<WatchItemView>)> {
    let Opened { txn, .. } = open(&cx, &caller, id).await?;
    txn.rollback().await?;
    let scope = TenantScope::of(&caller);
    let supplier = Supplier::named(&cx, &scope, &request.provider_id).await?;
    let offered = supplier.is_some_and(|supplier| supplier.offer(&request.capability).is_some());
    if !offered {
        return Err(Problem::bad_request(UNKNOWN_OPERATION).into());
    }
    let new = NewWatch {
        id: cx.ids().next(),
        project: id,
        name: request.name,
        kind: request.kind.stored().to_owned(),
        provider: request.provider_id,
        capability: request.capability,
        input: request.input,
        source: None,
        at: cx.now(),
    };
    let txn = cx.txn(&scope).await?;
    let saved = watches::keep(&txn, scope.workspace().0, new).await?;
    txn.commit().await?;
    Ok((StatusCode::CREATED, Json(saved.into())))
}

/// List the watchlist
///
/// The checks a project keeps, the newest first.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/watchlist",
    operation_id = "listWatch",
    tag = "Watchlist",
    params(("id" = Uuid, Path, description = "The project."), Paging),
    responses((status = 200, description = "The checks of the project.", body = Vec<WatchItemView>))
)]
pub(crate) async fn list_watch(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Query(paging): Query<Paging>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<WatchItemView>>> {
    let Opened { txn, .. } = open(&cx, &caller, id).await?;
    let page = (paging.limit(), paging.offset());
    let rows = watches::page(&txn, id, page).await?;
    txn.rollback().await?;
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

/// Run a saved check
///
/// Queues a run of the check now, as a run started by hand. External suppliers can incur usage charges. Reuse a
/// request key for the same action.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/watchlist/{itemId}/runs",
    operation_id = "runWatch",
    tag = "Watchlist",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("itemId" = Uuid, Path, description = "The check."),
        (
            "Idempotency-Key" = Option<String>,
            Header,
            description = "Reuse to retrieve an already submitted run with identical inputs.",
            min_length = 1,
            max_length = 160,
            pattern = "^[A-Za-z0-9_:.\\-]+$",
            nullable = false,
        ),
    ),
    responses((status = 202, description = "The queued run, or the run of a repeated key as it is now.", body = RunView))
)]
pub(crate) async fn run_watch(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    SentKey(key): SentKey,
    Path((id, item)): Path<(Uuid, Uuid)>,
) -> ApiResult<(StatusCode, Json<RunView>)> {
    let asked = watch_of(&cx, &caller, id, item).await?;
    let run = start(&cx, &caller, key, id, asked).await?;
    Ok((StatusCode::ACCEPTED, Json(run)))
}

/// The run a check of the project measures with, or the refusal of a check it does not keep.
pub(super) async fn watch_of(
    cx: &ModuleContext,
    caller: &Principal,
    id: Uuid,
    item: Uuid,
) -> ApiResult<Asked> {
    let Opened { txn, .. } = open(cx, caller, id).await?;
    let found = watches::find(&txn, id, item).await?;
    txn.rollback().await?;
    let row = found.ok_or_else(|| Problem::not_found(NOT_FOUND))?;
    Ok(Asked {
        provider: row.provider_id,
        capability: row.capability,
        input: row.input.as_object().cloned().unwrap_or_default(),
    })
}
