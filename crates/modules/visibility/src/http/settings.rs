// SPDX-License-Identifier: Apache-2.0
//! How long a project keeps an answer. It keeps everything until an owner chooses a number of months, and sees before
//! that which answers would leave. The daily figures stay after the answers left.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::{ApiResult, Body, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::Date;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{Opened, open};
use crate::domain::caps::day_of;
use crate::domain::retention::{Leaving, still_leaving, told_today};
use crate::retiring::{choose, months_kept};
use crate::settings::MOST_MONTHS;
use crate::store::retention::{answers_through, retention_of, told};
use crate::tables::setup::retention;

const WRONG_MONTHS: &str = "Keep answers for 1 to 1,200 months, or keep everything.";
pub(super) const NO_TOOL: &str = "An owner chooses in the app how long answers are kept, and sees there which of them would leave: those that left do not come back.";
pub(super) const FOR_RETENTION: &str = "choose how long the answers of a project are kept";
pub(super) const NOT_IN_DEMO: &str =
    "The demo keeps every answer. In your own workspace an owner chooses how long they are kept.";

/// What a project sets for its answers, and what leaves next.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SettingsView {
    /// How many months an answer is kept; empty while the project keeps everything.
    pub(crate) retention_months: Option<u32>,
    /// Whether an owner chose this for the project. If not, it is what the operator of the installation set, or
    /// everything.
    pub(crate) chosen: bool,
    /// The last day whose answers were removed, as `YYYY-MM-DD`; empty while none were.
    pub(crate) removed_through: Option<String>,
    /// The answers an owner was told of that leave next; empty while none do.
    pub(crate) leaving: Option<LeavingView>,
}

/// Answers that leave.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LeavingView {
    /// The last day whose answers leave, as `YYYY-MM-DD`.
    pub(crate) through: String,
    /// The day they leave, as `YYYY-MM-DD`.
    pub(crate) on: String,
    /// That day has come: they leave as soon as each of them is read and counted.
    pub(crate) due: bool,
    pub(crate) answers: u64,
}

/// What a person saves of the settings.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SettingsInput {
    /// From 1 to 1,200 months. Empty keeps everything.
    #[serde(default)]
    pub(crate) retention_months: Option<i32>,
}

/// A number of months an owner thinks of.
#[derive(Debug, Clone, Copy, Deserialize, IntoParams, JsonSchema)]
#[into_params(parameter_in = Query)]
pub(crate) struct Months {
    /// From 1 to 1,200.
    pub(crate) months: i32,
}

/// What would leave under a number of months, if an owner chose it now.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LeavingPreview {
    /// The answers that would leave first; empty while the months cover every answer there is.
    pub(crate) leaving: Option<LeavingView>,
}

pub(crate) fn get_settings_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_settings"))
        .no_outside_text()
        .description("Read how many months a project keeps its answers from answer engines, none when it keeps everything, and which answers leave next.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// Answers that leave, with how many they are; none where there are none.
async fn view_of_leaving(
    txn: &TenantTxn,
    project: Uuid,
    leaving: Option<Leaving>,
    today: Date,
) -> Result<Option<LeavingView>, DbErr> {
    let Some(leaving) = leaving else {
        return Ok(None);
    };
    let answers = answers_through(txn, project, leaving.through).await?;
    Ok((answers > 0).then(|| LeavingView {
        through: leaving.through.to_string(),
        on: leaving.on.to_string(),
        due: today >= leaving.on,
        answers,
    }))
}

/// The answers of a project that were told to leave and still do.
pub(crate) async fn leaving_next(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: Uuid,
    row: Option<&retention::Model>,
) -> Result<Option<LeavingView>, DbErr> {
    let months = months_kept(cx, row);
    let today = day_of(cx.now());
    let leaving = told(row).and_then(|told| still_leaving(told, today, months));
    view_of_leaving(txn, project, leaving, today).await
}

async fn view_of(cx: &ModuleContext, opened: &Opened) -> ApiResult<SettingsView> {
    let (txn, project) = (&opened.txn, opened.project);
    let row = retention_of(txn, project).await?;
    Ok(SettingsView {
        retention_months: months_kept(cx, row.as_ref()),
        chosen: row.as_ref().is_some_and(|row| row.chosen),
        leaving: leaving_next(cx, txn, project, row.as_ref()).await?,
        removed_through: row
            .and_then(|row| row.removed_through)
            .map(|day| day.to_string()),
    })
}

fn checked(months: i32) -> Result<u32, Problem> {
    let months = u32::try_from(months).ok();
    let months = months.filter(|months| (1..=MOST_MONTHS).contains(months));
    months.ok_or_else(|| Problem::new(422, "invalid_retention", WRONG_MONTHS))
}

/// Ask which answers would leave under a number of months
///
/// Nothing is saved and nobody is told. An owner sees it before choosing.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/settings/leaving",
    operation_id = "previewVisibilityLeaving",
    params(("id" = Uuid, Path, description = "The project."), Months),
    responses(
        (status = 200, description = "The answers that would leave first, and when.", body = LeavingPreview),
        (status = 422, description = "The months are not from 1 to 1,200.")
    )
)]
pub(crate) async fn preview_visibility_leaving(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(asked): Query<Months>,
) -> ApiResult<Json<LeavingPreview>> {
    let months = checked(asked.months)?;
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let today = day_of(cx.now());
    let leaving = view_of_leaving(&txn, project, told_today(today, months), today).await?;
    Ok(Json(LeavingPreview { leaving }))
}

/// Read what a project sets for its answers
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/settings",
    operation_id = "getVisibilitySettings",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The settings, and the answers that leave next.", body = SettingsView))
)]
pub(crate) async fn get_visibility_settings(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SettingsView>> {
    let opened = open(&cx, &caller, id).await?;
    Ok(Json(view_of(&cx, &opened).await?))
}

/// Choose how long a project keeps its answers
///
/// Only an owner chooses. Answers leave by whole months, at the earliest two weeks after this. The daily figures stay.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/visibility/settings",
    operation_id = "saveVisibilitySettings",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = SettingsInput,
    responses(
        (status = 200, description = "The settings.", body = SettingsView),
        (status = 422, description = "The months are not from 1 to 1,200.")
    )
)]
pub(crate) async fn save_visibility_settings(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<SettingsInput>,
) -> ApiResult<Json<SettingsView>> {
    let months = input.retention_months;
    months.map(checked).transpose()?;
    let opened = open(&cx, &caller, id).await?;
    choose(&cx, &opened.txn, opened.project, months, &caller).await?;
    let view = view_of(&cx, &opened).await?;
    opened.txn.commit().await?;
    Ok(Json(view))
}
