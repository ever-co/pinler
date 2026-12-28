// SPDX-License-Identifier: Apache-2.0
//! How far each connection of a project read, and days a person asks to be read again.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::contract::Nothing;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote};
use ever_pinler_site_source_api::Day;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::views::{SiteDataConnectionView, SiteDataDaysView, SiteDataImportView, data_name};
use super::{Opened, open, source_failed, unreachable};
use crate::domain::days::{Days, RepairRefused, repair};
use crate::import::{self, first_import_months};
use crate::reach;
use crate::store;
use crate::store::connections::{connection_to, connections_of, day_counts, latest_imports};
use crate::tables::kinds::{ConnectionState, Data};

/// One connection and what it read so far.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiteDataConnectionStatusView {
    pub(crate) connection: SiteDataConnectionView,
    /// For each kind of data it reads.
    pub(crate) days: Vec<SiteDataDaysView>,
}

/// The connections of a project and how far each read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiteDataStatusView {
    pub(crate) connections: Vec<SiteDataConnectionStatusView>,
}

/// Days a person asks to be read again.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SiteDataImportInput {
    /// The source plugin of the connection.
    pub(crate) plugin_id: String,
    /// The oldest day, as `YYYY-MM-DD`.
    pub(crate) from: String,
    /// The newest day, at most yesterday.
    pub(crate) to: String,
    /// `search` or `visits`; every kind the connection reads when left out.
    #[serde(default)]
    pub(crate) data: Option<String>,
}

/// The imports started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiteDataImportsView {
    pub(crate) imports: Vec<SiteDataImportView>,
}

/// Read how far each source of a project read
#[utoipa::path(
    get,
    path = "/v1/projects/{projectId}/site-data/status",
    operation_id = "getSiteDataStatus",
    params(("projectId" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Each connection with its days and its newest import.", body = SiteDataStatusView))
)]
pub(crate) async fn get_site_data_status(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
) -> ApiResult<Json<SiteDataStatusView>> {
    let opened = open(&cx, &caller, project).await?;
    let txn = cx.txn(&opened.scope).await?;
    let mut connections = Vec::new();
    for row in connections_of(&txn, opened.id()).await? {
        let latest = latest_imports(&txn, row.id).await?;
        let read = [
            (Data::Search, row.gives_search),
            (Data::Visits, row.gives_visits),
        ];
        let mut days = Vec::new();
        for (data, gives) in read {
            if gives {
                let counts = day_counts(&txn, row.id, data).await?;
                days.push(SiteDataDaysView::of(data, &counts, latest.get(&data)));
            }
        }
        let connection = SiteDataConnectionView::from(&row);
        connections.push(SiteDataConnectionStatusView { connection, days });
    }
    txn.rollback().await?;
    Ok(Json(SiteDataStatusView { connections }))
}

fn day(text: &str) -> Result<Day, Problem> {
    let refused = || Problem::new(422, "invalid_day", "Give the day as YYYY-MM-DD.");
    Day::parse(text).ok_or_else(refused)
}

fn data_asked(asked: Option<&str>) -> Result<Vec<Data>, Problem> {
    match asked {
        None => Ok(vec![Data::Search, Data::Visits]),
        Some(asked) => [Data::Search, Data::Visits]
            .into_iter()
            .find(|data| data_name(*data) == asked)
            .map(|data| vec![data])
            .ok_or_else(|| Problem::new(422, "invalid_data", "Choose search or visits.")),
    }
}

fn repair_refused(refused: RepairRefused) -> Problem {
    let sentence = match refused {
        RepairRefused::Backwards => "The first day must not come after the last.".to_owned(),
        RepairRefused::Future => "A source gives days up to yesterday.".to_owned(),
        RepairRefused::TooOld(first) => {
            format!("This source gives days from {first} on.")
        }
    };
    Problem::new(422, "invalid_days", sentence)
}

/// The account the project's connection of a source reads with, when it names one.
async fn account_of(cx: &ModuleContext, opened: &Opened, plugin: &str) -> ApiResult<Option<Uuid>> {
    let txn = cx.txn(&opened.scope).await?;
    let known = connection_to(&txn, opened.id(), plugin).await?;
    txn.rollback().await?;
    Ok(known.and_then(|known| known.account_id))
}

/// Read days of a source again
///
/// The days are read again as a whole and replace what was kept, newest first. The connection must still read, and no
/// import of the same data may be running.
#[utoipa::path(
    post,
    path = "/v1/projects/{projectId}/site-data/imports",
    operation_id = "startSiteDataImport",
    params(("projectId" = Uuid, Path, description = "The project.")),
    request_body = SiteDataImportInput,
    responses((status = 200, description = "The imports started, one for each kind of data.", body = SiteDataImportsView))
)]
pub(crate) async fn start_site_data_import(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
    Body(input): Body<SiteDataImportInput>,
) -> ApiResult<Json<SiteDataImportsView>> {
    let asked = Days {
        first: day(&input.from)?,
        last: day(&input.to)?,
    };
    let data = data_asked(input.data.as_deref())?;
    let opened = open(&cx, &caller, project).await?;
    let plugin = &input.plugin_id;
    let account = account_of(&cx, &opened, plugin).await?;
    let source = match reach::source(&cx, &opened.scope, plugin, account).await {
        Ok(source) => source,
        Err(why) => return Err(unreachable(&cx, &opened, plugin, why).await),
    };
    let description = source.describe(&opened.call, Nothing {}).await;
    let description = description.map_err(|failed| source_failed(&failed))?;
    let today = Day(cx.now().date());
    let months = first_import_months(&cx);
    let days = repair(today, asked, description.keeps_days, months).map_err(repair_refused)?;
    let txn = cx.txn(&opened.scope).await?;
    let known = connection_to(&txn, opened.id(), plugin).await?;
    let Some(connection) = known else {
        return Err(Problem::not_found("Connection was not found.").into());
    };
    if !matches!(
        connection.state,
        ConnectionState::FirstImport | ConnectionState::Ready
    ) {
        let sentence = "Connect this source again before reading days again.";
        return Err(Problem::conflict("not_reading", sentence).into());
    }
    for one in &data {
        if store::has_open_import(&txn, connection.id, *one).await? {
            let sentence =
                "An import of these days is still running. Start again when it has finished.";
            return Err(Problem::conflict("import_running", sentence).into());
        }
    }
    let planned = import::repair(&cx, &txn, &connection, &data, days).await?;
    txn.commit().await?;
    let imports = planned.iter().map(SiteDataImportView::from).collect();
    Ok(Json(SiteDataImportsView { imports }))
}

pub(crate) fn get_status_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_site_data_status"))
        .description("Read how far each source of a project read: its state, the days read, cut, empty and failed, the oldest and newest day, and its newest import with its progress in days.")
        .hints(ToolHints::reads())
}

pub(crate) fn start_import_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("start_site_data_import"))
        .description("Read a range of days of a connected source again, up to yesterday. Each day is replaced as a whole.")
        .hints(hints)
}
