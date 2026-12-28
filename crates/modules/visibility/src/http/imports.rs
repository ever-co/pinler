// SPDX-License-Identifier: Apache-2.0
//! The sources of answers asked before a project imports from: the live app's runs through its public operations, or
//! the export of a self-hosted install. Each is read every hour from where its last read ended.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_answer_history_api::AnswerHistory;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{Opened, open};
use crate::domain::imported::source_project;
use crate::importing::{import_soon, sources, title_of};
use crate::store::imports::{NewImport, add_import, imports_of, remove_import};
use crate::store::retention::retention_of;
use crate::tables::work::import;

const NO_SUCH_SOURCE: &str =
    "The workspace has no source of stored answers by this name switched on.";
const ALREADY_IMPORTING: &str = "The project imports this project of the source already.";
const NO_SUCH_IMPORT: &str = "The project has no import of this id.";

/// What a project imports and what it could import from.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportsView {
    /// The sources of answers asked before that the workspace has switched on.
    pub(crate) sources: Vec<SourceView>,
    /// The sources this project imports from, the oldest first.
    pub(crate) imports: Vec<ImportView>,
    /// The day up to which answers of a source stay out, as `YYYY-MM-DD`, because the project removed its own answers up
    /// to it. Empty while it never did.
    pub(crate) left_out_through: Option<String>,
}

/// A source of answers asked before.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SourceView {
    /// The plugin that reads it.
    pub(crate) plugin: String,
    /// Its name for people, as the plugin gives it.
    pub(crate) title: String,
}

/// A source a project imports from, and where its import stands.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportView {
    pub(crate) id: Uuid,
    /// The plugin that reads the source.
    pub(crate) plugin: String,
    /// The project as the source names it.
    pub(crate) source_project: String,
    /// The answers the import kept so far. An answer is kept once, however often the source is read.
    pub(crate) imported: u64,
    /// When the source was last read to its end; none before its first full read.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub(crate) read_at: Option<OffsetDateTime>,
    /// The code of the failure of the last read, while the source fails. It is read again every hour from the same
    /// place.
    pub(crate) failure: Option<String>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub(crate) failed_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) created_at: OffsetDateTime,
}

impl From<import::Model> for ImportView {
    fn from(row: import::Model) -> Self {
        Self {
            id: row.id,
            plugin: row.plugin_id,
            source_project: row.source_project,
            imported: u64::try_from(row.imported).unwrap_or_default(),
            read_at: row.read_at,
            failure: row.failure,
            failed_at: row.failed_at,
            created_at: row.created_at,
        }
    }
}

/// A source a project starts to import from.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ImportInput {
    /// The plugin that reads the source, one of the sources of the list.
    pub(crate) plugin: String,
    /// The project as the source names it, such as its id in the live app.
    pub(crate) source_project: String,
}

pub(crate) fn list_imports_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_visibility_imports"))
        .description("List the sources of answers asked before that a project imports from, with how many answers each brought, when it was last read to its end and why its last read failed; the sources the workspace has switched on; and the day up to which answers stay out, because the project removed its own up to it.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn add_import_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("add_visibility_import"))
        .description("Start to import the answers a source keeps of a project, such as the answer runs of the live app: they are read at once and then every hour, and each answer is kept once, with its engine, prompt, market and time. New prompts come in switched off, so no engine is asked. Where a model reads the answers of the project, each imported one costs one short call.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn remove_import_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("remove_visibility_import"))
        .changes(super::shown::import("Removes this import."))
        .no_outside_text()
        .description("Stop importing from a source. The answers it brought stay.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .rename(Member::path("importId"), "importId")
}

/// The sources a project imports answers asked before from
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/imports",
    operation_id = "listVisibilityImports",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The imports of the project and the sources it could import from.", body = ImportsView))
)]
pub(crate) async fn list_visibility_imports(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ImportsView>> {
    let scope = TenantScope::of(&caller);
    let found = sources(&cx, &scope).await?;
    let states = cx.plugins::<dyn AnswerHistory>(&scope).await?;
    let sources = found
        .into_iter()
        .map(|(plugin, _)| SourceView {
            title: title_of(&states, &plugin),
            plugin,
        })
        .collect();
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let rows = imports_of(&txn, project).await?;
    let imports = rows.into_iter().map(ImportView::from).collect();
    let kept = retention_of(&txn, project).await?;
    let left_out_through = kept.and_then(|kept| kept.removed_through);
    Ok(Json(ImportsView {
        sources,
        imports,
        left_out_through: left_out_through.map(|day| day.to_string()),
    }))
}

/// Start to import the answers a source keeps of a project
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/visibility/imports",
    operation_id = "addVisibilityImport",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = ImportInput,
    responses(
        (status = 201, description = "The import, read at once.", body = ImportView),
        (status = 400, description = "The project at the source is not named."),
        (status = 409, description = "The project imports this project of the source already."),
        (status = 422, description = "The workspace has no such source switched on.")
    )
)]
pub(crate) async fn add_visibility_import(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<ImportInput>,
) -> ApiResult<(StatusCode, Json<ImportView>)> {
    let named = source_project(&input.source_project)?;
    let found = sources(&cx, &TenantScope::of(&caller)).await?;
    if !found.iter().any(|(plugin, _)| *plugin == input.plugin) {
        return Err(Problem::new(422, "unknown_source", NO_SUCH_SOURCE).into());
    }
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let saved = imports_of(&txn, project).await?;
    let taken = saved
        .iter()
        .any(|row| row.plugin_id == input.plugin && row.source_project == named);
    if taken {
        return Err(Problem::conflict("import_saved", ALREADY_IMPORTING).into());
    }
    let new = NewImport {
        project,
        plugin: &input.plugin,
        source_project: &named,
    };
    let row = add_import(&txn, cx.ids(), new, cx.now()).await?;
    import_soon(&cx, &txn, row.id).await?;
    txn.commit().await?;
    Ok((StatusCode::CREATED, Json(ImportView::from(row))))
}

/// Stop importing from a source
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/visibility/imports/{importId}",
    operation_id = "removeVisibilityImport",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("importId" = Uuid, Path, description = "The import.")
    ),
    responses(
        (status = 204, description = "The source is no longer read. The answers it brought stay."),
        (status = 404, description = "The project has no import of this id.")
    )
)]
pub(crate) async fn remove_visibility_import(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, import)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    if !remove_import(&txn, project, import).await? {
        return Err(Problem::not_found(NO_SUCH_IMPORT).into());
    }
    txn.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
