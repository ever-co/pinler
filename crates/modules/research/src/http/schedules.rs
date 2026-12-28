// SPDX-License-Identifier: Apache-2.0
//! Schedules: a run repeated every so many minutes, made from a request or from a check of the watchlist, listed, and
//! paused or resumed. A schedule is checked against its supplier as a run is, and repeats only a live measurement.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiError, ApiResult, Body, Paging, Path, Query, SentKey};
use ever_pinler_module_api::ModuleContext;
use uuid::Uuid;

use super::watches::watch_of;
use super::{Opened, open};
use crate::due::turn;
use crate::named_id::named_id;
use crate::schedules::{self, NewSchedule};
use crate::starts::{InDemo, key_taken, same_request, usable};
use crate::supplier::Asked;
use crate::tables::schedule;
use crate::views::{ScheduleRequest, ScheduleView, ToggleSchedule, WatchScheduleRequest};

/// A schedule repeats what a supplier measures, never a saved snapshot.
const LIVE_ONLY: &str =
    "Schedule a live measurement. An imported snapshot can only be measured on demand.";
/// The sentence of a schedule the project does not have.
const NOT_FOUND: &str = "Schedule was not found.";

/// Schedule a research operation
///
/// Repeats a run of the operation every so many minutes, the first one interval from now. Each run uses the supplier
/// like a run started by hand and can incur usage charges. Reuse a request key for the same action.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/schedules",
    operation_id = "createSchedule",
    tag = "Schedules",
    params(
        ("id" = Uuid, Path, description = "The project."),
        (
            "Idempotency-Key" = Option<String>,
            Header,
            description = "Reuse to retrieve the schedule an earlier request with identical inputs made.",
            min_length = 1,
            max_length = 160,
            pattern = "^[A-Za-z0-9_:.\\-]+$",
            nullable = false,
        ),
    ),
    request_body = ScheduleRequest,
    responses((status = 201, description = "The schedule, or the schedule of a repeated key as it is now.", body = ScheduleView))
)]
pub(crate) async fn create_schedule(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    SentKey(key): SentKey,
    Path(id): Path<Uuid>,
    Body(request): Body<ScheduleRequest>,
) -> ApiResult<(StatusCode, Json<ScheduleView>)> {
    let asked = Asked {
        provider: request.provider_id,
        capability: request.capability,
        input: request.input,
    };
    let repeated = Repeated {
        asked,
        interval_minutes: request.interval_minutes,
    };
    let saved = schedule(&cx, &caller, key, id, repeated).await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

/// Schedule a saved check
///
/// Repeats a check of the watchlist every so many minutes. Each run can incur usage charges. Reuse a request key for
/// the same action.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/watchlist/{itemId}/schedules",
    operation_id = "scheduleWatch",
    tag = "Watchlist",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("itemId" = Uuid, Path, description = "The check."),
        (
            "Idempotency-Key" = Option<String>,
            Header,
            description = "Reuse to retrieve the schedule an earlier request with identical inputs made.",
            min_length = 1,
            max_length = 160,
            pattern = "^[A-Za-z0-9_:.\\-]+$",
            nullable = false,
        ),
    ),
    request_body = WatchScheduleRequest,
    responses((status = 201, description = "The schedule, or the schedule of a repeated key as it is now.", body = ScheduleView))
)]
pub(crate) async fn schedule_watch(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    SentKey(key): SentKey,
    Path((id, item)): Path<(Uuid, Uuid)>,
    Body(request): Body<WatchScheduleRequest>,
) -> ApiResult<(StatusCode, Json<ScheduleView>)> {
    let repeated = Repeated {
        asked: watch_of(&cx, &caller, id, item).await?,
        interval_minutes: request.interval_minutes,
    };
    let saved = schedule(&cx, &caller, key, id, repeated).await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

/// A run to repeat, and how often.
struct Repeated {
    asked: Asked,
    interval_minutes: i32,
}

/// The schedule an earlier request with this key made, or the refusal of a key another request used. The id of such a
/// schedule is made of the key.
async fn replayed(
    txn: &TenantTxn,
    project: Uuid,
    keyed: Option<Uuid>,
    Repeated {
        asked,
        interval_minutes,
    }: &Repeated,
) -> ApiResult<Option<schedule::Model>> {
    let Some(id) = keyed else {
        return Ok(None);
    };
    let Some(found) = schedules::find(txn, project, id).await? else {
        return Ok(None);
    };
    let same_run = same_request(asked, &found.provider_id, &found.capability, &found.input);
    if !same_run || found.interval_minutes != *interval_minutes {
        return Err(key_taken().into());
    }
    Ok(Some(found))
}

/// Stores a schedule with the first turn of its chain, once the supplier would take its run, as the old app did. A
/// repeated key answers the schedule it made.
async fn schedule(
    cx: &ModuleContext,
    caller: &Principal,
    key: Option<String>,
    id: Uuid,
    repeated: Repeated,
) -> ApiResult<ScheduleView> {
    let Opened { txn, project } = open(cx, caller, id).await?;
    let keyed = key.map(|key| named_id(id, &format!("pinler/schedule/{key}")));
    let earlier = replayed(&txn, id, keyed, &repeated).await?;
    txn.rollback().await?;
    if let Some(earlier) = earlier {
        return Ok(earlier.into());
    }
    let asked = &repeated.asked;
    let call = cx.call(&caller.workspace);
    let supplier = usable(cx, &call, asked, InDemo::Refused).await?;
    supplier.plan(cx, &call, asked.request(&project)).await?;
    let samples = supplier.sample_fields(&asked.capability);
    if samples.iter().any(|field| asked.input.contains_key(field)) {
        return Err(Problem::bad_request(LIVE_ONLY).into());
    }
    let new = NewSchedule {
        id: keyed.unwrap_or_else(|| cx.ids().next()),
        project: id,
        provider: asked.provider.clone(),
        capability: asked.capability.clone(),
        input: asked.input.clone(),
        interval_minutes: repeated.interval_minutes,
        at: cx.now(),
    };
    let new_id = new.id;
    let scope = TenantScope::of(caller);
    let txn = cx.txn(&scope).await?;
    let is_new = schedules::insert(&txn, scope.workspace().0, new).await?;
    let saved = replayed(&txn, id, Some(new_id), &repeated).await?;
    let saved = saved.ok_or_else(|| ApiError::internal("a stored schedule could not be read"))?;
    if is_new {
        cx.jobs().add(&txn, turn(&saved, cx.now())).await?;
    }
    txn.commit().await?;
    Ok(saved.into())
}

/// List schedules
///
/// The schedules of a project, the newest first, with their interval, next run and whether they run.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/schedules",
    operation_id = "listSchedules",
    tag = "Schedules",
    params(("id" = Uuid, Path, description = "The project."), Paging),
    responses((status = 200, description = "The schedules of the project.", body = Vec<ScheduleView>))
)]
pub(crate) async fn list_schedules(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Query(paging): Query<Paging>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<ScheduleView>>> {
    let Opened { txn, .. } = open(&cx, &caller, id).await?;
    let page = (paging.limit(), paging.offset());
    let rows = schedules::page(&txn, id, page).await?;
    txn.rollback().await?;
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

/// Pause or resume a schedule
///
/// A paused schedule keeps its next time. Resumed after that time has passed, it runs once at once.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/schedules/{scheduleId}",
    operation_id = "updateSchedule",
    tag = "Schedules",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("scheduleId" = Uuid, Path, description = "The schedule.")
    ),
    request_body = ToggleSchedule,
    responses((status = 200, description = "The schedule.", body = ScheduleView))
)]
pub(crate) async fn update_schedule(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, schedule_id)): Path<(Uuid, Uuid)>,
    Body(request): Body<ToggleSchedule>,
) -> ApiResult<Json<ScheduleView>> {
    let Opened { txn, .. } = open(&cx, &caller, id).await?;
    let found = schedules::find(&txn, id, schedule_id).await?;
    let Some(row) = found else {
        txn.rollback().await?;
        return Err(Problem::not_found(NOT_FOUND).into());
    };
    let saved = schedules::set_enabled(&txn, row, request.enabled).await?;
    if saved.enabled {
        cx.jobs().add(&txn, turn(&saved, cx.now())).await?;
    }
    txn.commit().await?;
    Ok(Json(saved.into()))
}
