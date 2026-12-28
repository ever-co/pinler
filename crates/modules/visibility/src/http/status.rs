// SPDX-License-Identifier: Apache-2.0
//! The status of the schedule of a project, for the person who runs it: the slots by what they wait for, the late slots
//! of the last day, and each engine's last day from its real slots and answers. An engine whose last attempt failed is
//! `failing`, and one that rests after five in a row is `paused`: both read red.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use sea_orm::ActiveEnum;
use serde::Serialize;
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::deletion::DeletionView;
use super::settings::{LeavingView, leaving_next};
use super::{Opened, open};
use crate::domain::ceilings::Budget;
use crate::domain::month::Month;
use crate::route_test::latest_since;
use crate::settings::{Ceiling, PromptCap};
use crate::store::budget::budget;
use crate::store::deletions::{held, running};
use crate::store::engines::{ceiling_told, engines_of};
use crate::store::health::{Day, Queue, days, late_since, queue};
use crate::store::pauses::paused_since;
use crate::store::retention::retention_of;
use crate::tables::setup::engine;
use crate::tables::work::route_test;

/// How far back the status looks.
const LAST_DAY: Duration = Duration::DAY;
/// The most late slots listed.
const MOST_LATE: u64 = 50;

/// The slots of the project that wait, by what they wait for.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QueueView {
    /// Due, and not tried yet.
    pub(crate) due: u64,
    /// Waiting for their next attempt after one failed: 15 minutes, then 30, 60 and 120.
    pub(crate) backing_off: u64,
    pub(crate) running: u64,
    /// Slow questions whose answer is collected later.
    pub(crate) collecting: u64,
}

/// A slot that never started within its grace.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LateSlotView {
    pub(crate) id: Uuid,
    pub(crate) prompt_id: Uuid,
    pub(crate) route: String,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) due_at: OffsetDateTime,
}

/// The last day of one engine of the project.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RouteStatusView {
    pub(crate) plugin: String,
    pub(crate) route: String,
    /// `ok`, `failing` (its last attempt failed), `paused` (it rests after five failures in a row), `late` (no answer
    /// past the time and grace of a slot since its last answer, or a slot of the last day never started) or `idle`
    /// (nothing asked in the last day).
    pub(crate) state: String,
    /// Slots of the last day that came back with an answer, a refusal or nothing.
    pub(crate) answered: u64,
    pub(crate) failed: u64,
    pub(crate) late: u64,
    /// Failed attempts of the route in the workspace since its last answer.
    pub(crate) failures_in_a_row: u32,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub(crate) failed_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub(crate) paused_until: Option<OffsetDateTime>,
    /// While the engine is late: the time of its first slot that went without an answer past its time and grace since
    /// its last answer.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub(crate) late_since: Option<OffsetDateTime>,
    /// The middle time from a question to its answer over the last day, in seconds.
    pub(crate) median_seconds: Option<u64>,
    /// Answers of the last day whose searches the engine showed.
    pub(crate) searches_shown: u64,
    /// Whether the engine shows the web searches behind its answers, as its latest answer of the last day says:
    /// `shown`, `hidden` (it searches and keeps them to itself) or `not_offered` (it does not search). None without an
    /// answer in the last day.
    pub(crate) searches: Option<String>,
    /// The daily test question of the last day on this route, asked with the operator's account, when the operator set
    /// one.
    pub(crate) test: Option<RouteTestView>,
}

/// The daily test question on a route, paid by the operator.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RouteTestView {
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) asked_at: OffsetDateTime,
    /// `answered`, `refused`, `empty`, `queued` or `failed`.
    pub(crate) outcome: String,
    /// From the question to the answer, when one came.
    pub(crate) seconds: Option<u32>,
    /// The code of the error, when it failed.
    pub(crate) code: Option<String>,
}

/// What the project holds.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HeldView {
    pub(crate) prompts: u64,
    pub(crate) answers: u64,
}

/// The status of the schedule of a project.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StatusView {
    pub(crate) queue: QueueView,
    /// The late slots of the last day, the latest first, at most 50.
    pub(crate) late: Vec<LateSlotView>,
    pub(crate) routes: Vec<RouteStatusView>,
    /// Since when the project is paused by a person; empty while it is tracked.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub(crate) paused_at: Option<OffsetDateTime>,
    pub(crate) held: HeldView,
    /// The deletion of what the project tracked, while it runs.
    pub(crate) deletion: Option<DeletionView>,
    /// When the monthly ceiling stopped a sample of the project this month and was not raised since: its checks pause.
    pub(crate) ceiling: Option<CeilingView>,
    /// The answers that leave next, told two weeks before, because they were kept for the months chosen.
    pub(crate) leaving: Option<LeavingView>,
}

/// The ceiling that paused the checks of the project, in millionths of a US dollar.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CeilingView {
    /// The month in UTC, as `YYYY-MM`.
    pub(crate) month: String,
    pub(crate) ceiling_micros: u64,
    pub(crate) spent_micros: u64,
}

const fn queue_view(queue: Queue) -> QueueView {
    QueueView {
        due: queue.due,
        backing_off: queue.backing_off,
        running: queue.running,
        collecting: queue.collecting,
    }
}

/// What an engine's last day says of it.
fn state_of(row: &engine::Model, day: &Day, now: OffsetDateTime) -> &'static str {
    if row.paused_until.is_some_and(|until| until > now) {
        "paused"
    } else if row.failures_in_a_row > 0 {
        "failing"
    } else if row.late_since.is_some() || day.late > 0 {
        "late"
    } else if day.answered + day.failed == 0 {
        "idle"
    } else {
        "ok"
    }
}

fn route_view(
    row: &engine::Model,
    day: &Day,
    tests: &[route_test::Model],
    now: OffsetDateTime,
) -> RouteStatusView {
    let test = tests
        .iter()
        .find(|one| one.plugin_id == row.plugin_id && one.route == row.engine_key);
    RouteStatusView {
        plugin: row.plugin_id.clone(),
        route: row.engine_key.clone(),
        state: state_of(row, day, now).to_owned(),
        answered: day.answered,
        failed: day.failed,
        late: day.late,
        failures_in_a_row: u32::try_from(row.failures_in_a_row).unwrap_or(0),
        failed_at: row.failed_at,
        paused_until: row.paused_until.filter(|until| *until > now),
        late_since: row.late_since,
        median_seconds: day.median_seconds(),
        searches_shown: day.searches_shown,
        searches: day.searches.map(|searches| searches.to_value()),
        test: test.map(test_view),
    }
}

fn test_view(test: &route_test::Model) -> RouteTestView {
    RouteTestView {
        asked_at: test.asked_at,
        outcome: test.outcome.clone(),
        seconds: test.seconds.and_then(|seconds| u32::try_from(seconds).ok()),
        code: test.code.clone(),
    }
}

pub(crate) fn get_status_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_status"))
        .no_outside_text()
        .description("Read how the answer-engine schedule of a project is doing: its slots by what they wait for, the late slots of the last day, and each engine's last day: answers, failures, late slots, speed, whether it shows, hides or does not run web searches and how many answers showed them, whether its route is failing, resting or late, and the operator's daily test of it; how many prompts and answers it holds, whether it is paused or being deleted, which answers leave next because they were kept for the months chosen, and whether the monthly ceiling paused the checks.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// The ceiling that paused the checks of the project this month, while it was not raised since.
fn stopped_by(budget: &Budget, told: i64, month: String) -> Option<CeilingView> {
    let ceiling = budget.ceiling_micros?;
    let told = u64::try_from(told).ok()?;
    if ceiling > told {
        return None;
    }
    Some(CeilingView {
        month,
        ceiling_micros: ceiling,
        spent_micros: budget.spent_micros,
    })
}

/// How the schedule of a project is doing.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/status",
    operation_id = "getVisibilityStatus",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The status of the schedule.", body = StatusView))
)]
pub(crate) async fn get_visibility_status(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<StatusView>> {
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let now = cx.now();
    let since = now - LAST_DAY;
    let engines = engines_of(&txn, project).await?;
    let waiting = queue(&txn, project, now).await?;
    let last_day = days(&txn, project, since).await?;
    let late = late_since(&txn, project, since, MOST_LATE).await?;
    let tests = latest_since(&cx, since).await?;
    let paused_at = paused_since(&txn, project).await?;
    let (prompts, answers) = held(&txn, project).await?;
    let deletion = running(&txn, project).await?.map(DeletionView::from);
    let kept = retention_of(&txn, project).await?;
    let leaving = leaving_next(&cx, &txn, project, kept.as_ref()).await?;
    let month = Month::of(now).written();
    let ceiling = match ceiling_told(&txn, project, &month).await? {
        Some(told) => {
            let scope = TenantScope::of(&caller);
            let set: Ceiling = cx.settings(&scope).await?;
            let cap: PromptCap = cx.settings(&scope).await?;
            let budget = budget(&txn, set.micros(), cap.prompts, now).await?;
            stopped_by(&budget, told, month)
        }
        None => None,
    };
    let route_of = |engine: Uuid| {
        let found = engines.iter().find(|one| one.id == engine);
        found.map_or_default(|one| one.engine_key.clone())
    };
    let none = Day::default();
    let routes = engines
        .iter()
        .filter(|row| !row.imported)
        .map(|row| route_view(row, last_day.get(&row.id).unwrap_or(&none), &tests, now))
        .collect();
    let late = late
        .into_iter()
        .map(|slot| LateSlotView {
            id: slot.id,
            prompt_id: slot.prompt_id,
            route: route_of(slot.engine_id),
            due_at: slot.due_at,
        })
        .collect();
    Ok(Json(StatusView {
        queue: queue_view(waiting),
        late,
        routes,
        paused_at,
        held: HeldView { prompts, answers },
        deletion,
        ceiling,
        leaving,
    }))
}
