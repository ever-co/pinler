// SPDX-License-Identifier: Apache-2.0
//! Connecting a property of a source to a project, and disconnecting it.
//!
//! A project reads at most one property of each source and its visits from one source. The property must cover the
//! project's domain. Connecting starts the first import; disconnecting stops every import and keeps the rows, unless the
//! person asks to erase them. Connecting the same property again goes on from the days already read.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use ever_pinler_auth::SignedIn;
use ever_pinler_core::contract::Nothing;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote};
use ever_pinler_site_source_api::{DataKind, SourceDescription, SourceProperty};
use schemars::JsonSchema;
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::sources::scope_kind_name;
use super::views::SiteDataConnectionView;
use super::{Opened, open, source_failed, unreachable};
use crate::import;
use crate::reach;
use crate::store::connections::{self, Chosen, connection_to, connections_of};
use crate::tables::kinds::ConnectionState;
use crate::tables::setup::connection;

/// The old sentence for a Search Console property that does not cover the project.
const SEARCH_CONSOLE_OUTSIDE: &str =
    "The Search Console property must cover the configured project domain.";
/// The same for every other source.
const PROPERTY_OUTSIDE: &str = "The property must cover the domain of this project.";

/// The property a person connects.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SiteDataConnectInput {
    /// The id of a property the account can read, as `listSiteDataProperties` gives it.
    pub(crate) property: String,
    /// The account of the source to read with: one the workspace saved beside its first, as
    /// `listSiteDataSources` lists them. Without it the first account reads.
    #[serde(default)]
    pub(crate) account_id: Option<Uuid>,
}

/// Whether disconnecting also erases what was read.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct SiteDataDisconnectQuery {
    /// Also erase every day the source gave. Without it the days stay and keep their source.
    #[serde(default)]
    pub(crate) erase: Option<bool>,
}

/// Whether a connection still reads.
const fn reads(state: ConnectionState) -> bool {
    matches!(state, ConnectionState::FirstImport | ConnectionState::Ready)
}

/// Whether the source is Search Console, whose refusal keeps the old sentence.
fn is_search_console(description: &SourceDescription) -> bool {
    let google = description.engine.as_deref() == Some("google");
    google && description.gives.contains(&DataKind::Search)
}

/// The property as the account lists it, when it covers the project.
fn chosen_property(
    opened: &Opened,
    description: &SourceDescription,
    properties: Vec<SourceProperty>,
    asked: &str,
) -> Result<SourceProperty, Problem> {
    let found = properties.into_iter().find(|property| property.id == asked);
    let Some(property) = found else {
        let sentence = format!("The connected account cannot read {asked}.");
        return Err(Problem::new(422, "unknown_property", sentence));
    };
    if property.scope.covers_site(&opened.project.domain) {
        return Ok(property);
    }
    let sentence = if is_search_console(description) {
        SEARCH_CONSOLE_OUTSIDE
    } else {
        PROPERTY_OUTSIDE
    };
    Err(Problem::new(400, "property_outside_project", sentence))
}

/// What the new connection reads.
fn chosen(
    opened: &Opened,
    plugin: &str,
    account: Option<Uuid>,
    description: &SourceDescription,
    property: SourceProperty,
) -> Chosen {
    let gives = |kind| description.gives.contains(&kind);
    Chosen {
        site_host: opened.project.domain.clone(),
        plugin_id: plugin.to_owned(),
        account_id: account,
        property: property.id,
        property_label: property.label,
        scope_kind: scope_kind_name(property.scope.kind),
        scope_value: property.scope.value,
        gives_search: gives(DataKind::Search),
        gives_visits: gives(DataKind::Visits),
        gives_index: gives(DataKind::Index),
        engine: description.engine.clone(),
    }
}

/// Refuses a connection the project cannot have: another property of a source whose days are kept, or a second source
/// of visits.
fn second_connection(
    known: Option<&connection::Model>,
    others: &[connection::Model],
    chosen: &Chosen,
) -> Result<(), Problem> {
    if let Some(known) = known.filter(|known| known.property != chosen.property) {
        let sentence = format!(
            "This source keeps the days of {}. Disconnect it and erase its days first.",
            known.property_label
        );
        return Err(Problem::conflict("other_property", sentence));
    }
    let visits = others.iter().find(|other| {
        other.plugin_id != chosen.plugin_id && other.gives_visits && reads(other.state)
    });
    if let Some(other) = visits.filter(|_| chosen.gives_visits) {
        let sentence = format!(
            "This project already reads its visits from {}. Disconnect it first.",
            other.plugin_id
        );
        return Err(Problem::conflict("visits_taken", sentence));
    }
    Ok(())
}

/// Connect a property of a source to a project
///
/// The property must be one the connected account reads and must cover the project's domain. Connecting starts the
/// first import, newest day first, and a daily import a day later. Connecting the property the project already reads
/// changes nothing; connecting it again after a disconnect goes on from the days already read.
#[utoipa::path(
    put,
    path = "/v1/projects/{projectId}/site-data/connections/{pluginId}",
    operation_id = "connectSiteData",
    params(
        ("projectId" = Uuid, Path, description = "The project."),
        ("pluginId" = String, Path, description = "The source plugin.")
    ),
    request_body = SiteDataConnectInput,
    responses((status = 200, description = "The connection, reading its first import.", body = SiteDataConnectionView))
)]
pub(crate) async fn connect_site_data(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((project, plugin)): Path<(Uuid, String)>,
    Body(input): Body<SiteDataConnectInput>,
) -> ApiResult<Json<SiteDataConnectionView>> {
    let opened = open(&cx, &caller, project).await?;
    let account = input.account_id;
    let source = match reach::source(&cx, &opened.scope, &plugin, account).await {
        Ok(source) => source,
        Err(why) => return Err(unreachable(&cx, &opened, &plugin, why).await),
    };
    let description = source.describe(&opened.call, Nothing {}).await;
    let description = description.map_err(|failed| source_failed(&failed))?;
    let properties = source.properties(&opened.call, Nothing {}).await;
    let properties = properties.map_err(|failed| source_failed(&failed))?;
    let property = chosen_property(&opened, &description, properties, &input.property)?;
    let chosen = chosen(&opened, &plugin, account, &description, property);
    let txn = cx.txn(&opened.scope).await?;
    let known = connection_to(&txn, opened.id(), &plugin).await?;
    let same = known
        .as_ref()
        .filter(|known| known.property == chosen.property && known.account_id == account)
        .filter(|known| reads(known.state));
    if let Some(same) = same {
        let view = SiteDataConnectionView::from(same);
        txn.rollback().await?;
        return Ok(Json(view));
    }
    let others = connections_of(&txn, opened.id()).await?;
    second_connection(known.as_ref(), &others, &chosen)?;
    let (ids, now) = (cx.ids(), cx.now());
    let made = connections::connect(&txn, ids, opened.id(), known, chosen, now).await?;
    import::start(&cx, &txn, &made, description.keeps_days).await?;
    txn.commit().await?;
    Ok(Json(SiteDataConnectionView::from(&made)))
}

/// Disconnect a source from a project
///
/// Its imports stop and nothing more is read. The days it gave stay and keep their source, unless `erase` asks to
/// remove them with the connection.
#[utoipa::path(
    delete,
    path = "/v1/projects/{projectId}/site-data/connections/{pluginId}",
    operation_id = "disconnectSiteData",
    params(
        ("projectId" = Uuid, Path, description = "The project."),
        ("pluginId" = String, Path, description = "The source plugin."),
        SiteDataDisconnectQuery
    ),
    responses(
        (status = 200, description = "The connection, switched off, with its days kept.", body = SiteDataConnectionView),
        (status = 204, description = "The connection and its days were erased.")
    )
)]
pub(crate) async fn disconnect_site_data(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((project, plugin)): Path<(Uuid, String)>,
    Query(query): Query<SiteDataDisconnectQuery>,
) -> ApiResult<Response> {
    let opened = open(&cx, &caller, project).await?;
    let txn = cx.txn(&opened.scope).await?;
    let known = connection_to(&txn, opened.id(), &plugin).await?;
    let Some(known) = known else {
        return Err(Problem::not_found("Connection was not found.").into());
    };
    import::stop(&cx, &txn, &known).await?;
    if query.erase.unwrap_or(false) {
        connections::erase(&txn, &known).await?;
        txn.commit().await?;
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    let stopped = connections::disconnect(&txn, &known, cx.now()).await?;
    txn.commit().await?;
    Ok(Json(SiteDataConnectionView::from(&stopped)).into_response())
}

/// The source and the account a change is about, as a person sees it when the call has to wait.
fn of_account(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("list_site_data_sources"))
        .shows("Source", "sources[pluginId=input.pluginId].title")
        .shows(
            "Account",
            "sources[pluginId=input.pluginId].moreAccounts[id=input.accountId].label",
        )
}

pub(crate) fn connect_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("connect_site_data"))
        .changes(of_account("Reads the figures of this property."))
        .description("Connect a property of a source to a project, which starts reading its search or visit data from the newest day back. It never takes a key: a source without an account answers with the link where a person connects one.")
        .hints(hints)
}

pub(crate) fn disconnect_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(true).idempotent(true);
    ToolNote::new(ToolName::from_static("disconnect_site_data"))
        .description("Disconnect a source from a project. Its imports stop; the days it gave stay unless erase is true.")
        .hints(hints)
}
