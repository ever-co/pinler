// SPDX-License-Identifier: Apache-2.0
//! Schedules: a run repeated every so many minutes, made from a request or from a check of the watchlist, listed, and
//! paused or resumed. A schedule is checked against its supplier as a run is, and repeats only a live measurement.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::contract::Call;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiError, ApiResult, Body, Paging, Path, Query, SentKey};
use ever_pinler_local_time::Zone;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{ProjectId, Projects};
use time::OffsetDateTime;
use uuid::Uuid;

use super::watches::watch_of;
use super::{Opened, open};
use crate::clock::{ChosenTime, DAY, WEEK};
use crate::due::turn;
use crate::named_id::named_id;
use crate::schedules::{self, NewSchedule};
use crate::starts::{InDemo, key_taken, same_request, usable};
use crate::supplier::Asked;
use crate::tables::schedule;
use crate::views::{
    ScheduleRequest, ScheduleTime, ScheduleView, ToggleSchedule, WatchScheduleRequest,
};

/// A schedule repeats what a supplier measures, never a saved snapshot.
const LIVE_ONLY: &str =
    "Schedule a live measurement. An imported snapshot can only be measured on demand.";
/// Every few hours has no hour of its own.
const WHOLE_DAYS: &str = "Choose an interval of whole days to run at a chosen time.";
/// Every few days has no day of the week of its own.
const WHOLE_WEEKS: &str = "Choose an interval of whole weeks to run on a chosen day.";
/// The sentence of an hour no clock shows.
const NO_TIME: &str = "Give the time as hours and minutes, such as 08:00.";
/// The sentence of a schedule the project does not have.
const NOT_FOUND: &str = "Schedule was not found.";

/// Schedule a research operation
///
/// Repeats a run of the operation every so many minutes, the first one interval from now. With an interval of whole days
/// it can run at a chosen time, and with whole weeks on a chosen day, both on the clock of the project. Each run uses the
/// supplier like a run started by hand and can incur usage charges. Reuse a request key for the same action.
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
    let repeated = Repeated::new(asked, request.interval_minutes, request.at.as_ref())?;
    let saved = schedule(&cx, &caller, key, id, repeated).await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

/// Schedule a saved check
///
/// Repeats a check of the watchlist every so many minutes. With an interval of whole days it can run at a chosen time, and
/// with whole weeks on a chosen day, both on the clock of the project. Each run can incur usage charges. Reuse a request
/// key for the same action.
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
    let asked = watch_of(&cx, &caller, id, item).await?;
    let repeated = Repeated::new(asked, request.interval_minutes, request.at.as_ref())?;
    let saved = schedule(&cx, &caller, key, id, repeated).await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

/// A run to repeat, and how often.
struct Repeated {
    asked: Asked,
    interval_minutes: i32,
    chosen: Option<ChosenTime>,
}

impl Repeated {
    /// Refuses a time no interval of this length comes back to.
    fn new(asked: Asked, interval_minutes: i32, at: Option<&ScheduleTime>) -> ApiResult<Self> {
        let chosen = at.map(|at| at.chosen().ok_or_else(|| Problem::bad_request(NO_TIME)));
        let chosen = chosen.transpose()?;
        if chosen.is_some() && interval_minutes % DAY != 0 {
            return Err(Problem::bad_request(WHOLE_DAYS).into());
        }
        let on_a_day = chosen.is_some_and(|chosen| chosen.weekday.is_some());
        if on_a_day && interval_minutes % WEEK != 0 {
            return Err(Problem::bad_request(WHOLE_WEEKS).into());
        }
        Ok(Self {
            asked,
            interval_minutes,
            chosen,
        })
    }

    /// The first run: the next time the clock of the project shows the chosen hour, or one interval from now.
    async fn first_run(
        &self,
        cx: &ModuleContext,
        call: &Call,
        project: ProjectId,
        now: OffsetDateTime,
    ) -> ApiResult<OffsetDateTime> {
        let Some(chosen) = self.chosen else {
            return Ok(schedules::one_interval_from(now, self.interval_minutes));
        };
        let projects = cx.service::<dyn Projects>(&call.scope()?).await?;
        let zone = projects.time_zone(call, project).await??;
        let first = Zone::named(&zone.name).and_then(|zone| chosen.first(&zone, now));
        first.ok_or_else(|| ApiError::internal(format!("no first run in {}", zone.name)))
    }
}

/// The schedule an earlier request with this key made, or the refusal of a key another request used. The id of such a
/// schedule is made of the key.
async fn replayed(
    txn: &TenantTxn,
    project: Uuid,
    keyed: Option<Uuid>,
    repeated: &Repeated,
) -> ApiResult<Option<schedule::Model>> {
    let Some(id) = keyed else {
        return Ok(None);
    };
    let Some(found) = schedules::find(txn, project, id).await? else {
        return Ok(None);
    };
    let asked = &repeated.asked;
    let same_run = same_request(asked, &found.provider_id, &found.capability, &found.input);
    let same_interval = found.interval_minutes == repeated.interval_minutes;
    if !same_run || !same_interval || ChosenTime::of(&found) != repeated.chosen {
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
    let now = cx.now();
    let first_run_at = repeated.first_run(cx, &call, project.id, now).await?;
    let new = NewSchedule {
        id: keyed.unwrap_or_else(|| cx.ids().next()),
        project: id,
        provider: asked.provider.clone(),
        capability: asked.capability.clone(),
        input: asked.input.clone(),
        interval_minutes: repeated.interval_minutes,
        chosen: repeated.chosen,
        first_run_at,
        at: now,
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
