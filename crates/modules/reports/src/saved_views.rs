// SPDX-License-Identifier: Apache-2.0
//! The saved views of a project: a report with its filters, kept under a name to open again. A view stores what to ask
//! and never an answer. Nothing is deleted: a view nobody needs is archived, and can come back.

use std::borrow::Cow;

use axum::Json;
use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use ever_pinler_audits_api::{AuditHistory, AuditsAsked, CompletedAudit};
use ever_pinler_auth::SignedIn;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiError, ApiResult, Body, Path, SentKey};
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_stable_json::sha256;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value, json};
use time::OffsetDateTime;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::schema::OneOfBuilder;
use utoipa::openapi::{ObjectBuilder, RefOr, Schema, Type};
use utoipa::{IntoParams, PartialSchema, ToSchema};
use uuid::Uuid;

use crate::filters::Filters;
use crate::query::{Asked, id};
use crate::saved::{self, Changed};
use crate::source;
use crate::tables::view::{self, Report};

const NOT_FOUND: &str = "Saved view unavailable.";
const NO_CHANGE: &str = "Choose a saved view change.";
const CHANGED: &str = "This saved view changed. Reload it before saving.";
const KEY_TAKEN: &str = "This request key was already used for another saved view.";
const NO_AUDIT: &str = "Selected audit unavailable for this project.";
const NO_FILTERS: &str = "filters must be an object";
const NOT_COMPARABLE: &str =
    "Select an earlier baseline and a later audit with matching recorded scope.";

/// The filters of a view, for the API document alone: those of an answer comparison or those of the audit history. The
/// routes check them by hand, with [`Filters`], so each wrong filter has a sentence of its own.
struct ViewFilters;

impl PartialSchema for ViewFilters {
    fn schema() -> RefOr<Schema> {
        let as_sent = |schema: RefOr<Schema>| {
            let mut schema = schema;
            if let RefOr::T(Schema::Object(object)) = &mut schema {
                object.extensions = Some(Extensions::from_iter([("x-as-sent", true)]));
            }
            schema
        };
        OneOfBuilder::new()
            .item(as_sent(ComparisonFilters::schema()))
            .item(as_sent(HistoryFilters::schema()))
            .description(Some("The filters of the report the view opens."))
            .extensions(Some(Extensions::from_iter([("x-message", NO_FILTERS)])))
            .into()
    }
}

impl ToSchema for ViewFilters {
    fn name() -> Cow<'static, str> {
        "SavedViewFilters".into()
    }
}

/// The two windows of an answer comparison, both ends of each counted, in UTC.
#[derive(ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[expect(dead_code, reason = "it only describes the body")]
struct ComparisonFilters {
    #[schema(value_type = String, format = Date)]
    baseline_from: String,
    #[schema(value_type = String, format = Date)]
    baseline_to: String,
    #[schema(value_type = String, format = Date)]
    current_from: String,
    #[schema(value_type = String, format = Date)]
    current_to: String,
    /// Number of groups to skip.
    #[schema(nullable = false, minimum = 0, maximum = 2_147_483_647)]
    offset: Option<u32>,
}

/// The days of an audit history and the two audits it compares, each on its own or none.
#[derive(ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[expect(dead_code, reason = "it only describes the body")]
struct HistoryFilters {
    #[schema(nullable = false, format = Date)]
    from: Option<String>,
    #[schema(nullable = false, format = Date)]
    to: Option<String>,
    #[schema(nullable = false)]
    baseline_id: Option<Uuid>,
    #[schema(nullable = false)]
    current_id: Option<Uuid>,
    /// Number of audits to skip.
    #[schema(nullable = false, minimum = 0, maximum = 2_147_483_647)]
    offset: Option<u32>,
}

/// A member that may be left out, and is not null when it is there.
fn given<'de, D: Deserializer<'de>, T: Deserialize<'de>>(read: D) -> Result<Option<T>, D::Error> {
    T::deserialize(read).map(Some)
}

/// A view to save.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = SavedViewRequest)]
pub(crate) struct NewView {
    #[schema(min_length = 1, max_length = 120, extensions(("x-trim" = json!(true))))]
    name: String,
    report: Report,
    #[schema(value_type = ViewFilters)]
    filters: Map<String, Value>,
}

/// A change of a view. A member left out stays as it is; new filters replace every filter.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = SavedViewPatch)]
pub(crate) struct ViewPatch {
    /// The revision the change was made on.
    #[schema(minimum = 1)]
    revision: i64,
    #[serde(default, deserialize_with = "given")]
    #[schema(nullable = false, min_length = 1, max_length = 120, extensions(("x-trim" = json!(true))))]
    name: Option<String>,
    #[serde(default, deserialize_with = "given")]
    #[schema(nullable = false)]
    report: Option<Report>,
    #[serde(default, deserialize_with = "given")]
    #[schema(value_type = ViewFilters)]
    filters: Option<Map<String, Value>>,
    /// Archives the view, or brings it back.
    #[serde(default, deserialize_with = "given")]
    #[schema(nullable = false)]
    archived: Option<bool>,
}

impl ViewPatch {
    fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.report.is_none()
            && self.filters.is_none()
            && self.archived.is_none()
    }
}

/// An audit a view selects.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SavedViewAudit)]
pub(crate) struct SelectedAudit {
    id: Uuid,
    #[serde(with = "ever_pinler_core::moment")]
    created_at: OffsetDateTime,
    /// The same text for every audit of the project that covered the same.
    series: String,
}

impl From<CompletedAudit> for SelectedAudit {
    fn from(audit: CompletedAudit) -> Self {
        Self {
            id: audit.id,
            created_at: audit.created_at,
            series: audit.scope,
        }
    }
}

/// The audits a view of the audit history selects.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub(crate) struct Selections {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    baseline: Option<SelectedAudit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    current: Option<SelectedAudit>,
}

impl From<[Option<CompletedAudit>; 2]> for Selections {
    fn from([baseline, current]: [Option<CompletedAudit>; 2]) -> Self {
        Self {
            baseline: baseline.map(Into::into),
            current: current.map(Into::into),
        }
    }
}

/// A saved view.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SavedView {
    id: Uuid,
    project_id: Uuid,
    name: String,
    report: Report,
    #[schema(value_type = ViewFilters)]
    filters: Value,
    #[schema(minimum = 1)]
    revision: i32,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    archived_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment")]
    created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    updated_at: OffsetDateTime,
    /// The audits it selects, as far as they are still there. A list of views leaves them out.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    selections: Option<Selections>,
}

impl SavedView {
    fn of(row: view::Model, selections: Option<Selections>) -> Self {
        Self {
            id: row.id,
            project_id: row.project_id,
            name: row.name,
            report: row.report,
            filters: row.filters,
            revision: row.revision,
            archived_at: row.archived_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
            selections,
        }
    }
}

/// A page of the saved views of a project.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SavedViewPage {
    items: Vec<SavedView>,
    has_more: bool,
    limit: u64,
    offset: u64,
}

/// Which views a list holds.
fn state() -> ObjectBuilder {
    ObjectBuilder::new()
        .schema_type(Type::String)
        .enum_values(Some(["active", "archived"]))
        .default(Some(json!("active")))
}

/// The query of the list, as the API document shows it. The route reads it itself, with [`Asked`].
#[derive(IntoParams)]
#[into_params(parameter_in = Query)]
#[expect(dead_code, reason = "it only describes the query")]
pub(crate) struct ViewsQuery {
    /// Active views, or the archived ones.
    #[param(schema_with = state, required = false)]
    state: Option<String>,
    /// Maximum results in a page.
    #[param(minimum = 1, maximum = 200, default = 50)]
    limit: Option<u32>,
    /// Number of rows to skip.
    #[param(minimum = 0, maximum = 2_147_483_647, default = 0)]
    offset: Option<u32>,
}

/// List a project's named active or archived report views
///
/// The last changed first. The audits a view selects come with the view itself.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/saved-views",
    operation_id = "listSavedViews",
    params(("id" = Uuid, Path, description = "The project."), ViewsQuery),
    responses((status = 200, description = "Views ordered by most recent change, then ID.", body = SavedViewPage))
)]
pub(crate) async fn list_saved_views(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<String>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<SavedViewPage>> {
    let asked = Asked::of(raw.as_deref());
    let project = id(&project)?;
    let page = asked.groups()?;
    let site = Site::of(&cx, &caller, project).await?;
    let is_archived = asked.is_archived()?;
    let txn = cx.txn(&site.scope).await?;
    let mut rows = saved::page(&txn, project, is_archived, page).await?;
    txn.rollback().await?;
    let most = usize::try_from(page.limit).unwrap_or(usize::MAX);
    let has_more = rows.len() > most;
    rows.truncate(most);
    let items = rows.into_iter().map(|row| SavedView::of(row, None));
    Ok(Json(SavedViewPage {
        items: items.collect(),
        has_more,
        limit: page.limit,
        offset: page.offset,
    }))
}

/// Read saved filters and their project-scoped audit references
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/saved-views/{viewId}",
    operation_id = "getSavedView",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("viewId" = Uuid, Path, description = "The saved view.")
    ),
    responses((status = 200, description = "Saved view and optional baseline/current audit selections.", body = SavedView))
)]
pub(crate) async fn get_saved_view(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((project, view)): Path<(String, String)>,
) -> ApiResult<Json<SavedView>> {
    let site = Site::of(&cx, &caller, id(&project)?).await?;
    let row = site.view(id(&view)?).await?;
    let selections = site.still_there(&Filters::stored(&row.filters)).await?;
    Ok(Json(SavedView::of(row, Some(selections))))
}

/// Save a named report with validated filters
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/saved-views",
    operation_id = "createSavedView",
    params(
        ("id" = Uuid, Path, description = "The project."),
        (
            "Idempotency-Key" = Option<String>,
            Header,
            description = "Reuse to retrieve the view the same request saved before.",
            min_length = 1,
            max_length = 160,
            pattern = "^[A-Za-z0-9_:.\\-]+$",
            nullable = false,
        ),
    ),
    request_body = NewView,
    responses((status = 201, description = "Stored view.", body = SavedView))
)]
pub(crate) async fn create_saved_view(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    SentKey(key): SentKey,
    Path(project): Path<String>,
    Body(new): Body<NewView>,
) -> ApiResult<(StatusCode, Json<SavedView>)> {
    let site = Site::of(&cx, &caller, id(&project)?).await?;
    let filters = Filters::of(new.report, &new.filters)?;
    let selections = site.selections(&filters).await?;
    let digest = sha256(&json!([new.name, new.report, filters.value()]));
    let row = view::Model {
        workspace_id: site.scope.workspace().uuid(),
        id: cx.ids().next(),
        project_id: site.project,
        name: new.name,
        report: new.report,
        filters: filters.value(),
        revision: 1,
        request_hash: key.is_some().then(|| digest.clone()),
        request_key: key.clone(),
        archived_at: None,
        created_at: cx.now(),
        updated_at: cx.now(),
    };
    let txn = cx.txn(&site.scope).await?;
    if saved::insert(&txn, row.clone()).await? {
        txn.commit().await?;
        let view = SavedView::of(row, Some(selections));
        return Ok((StatusCode::CREATED, Json(view)));
    }
    let made = saved::made_by(&txn, site.project, &key.unwrap_or_default()).await?;
    txn.rollback().await?;
    let made = made.filter(|made| made.request_hash.as_ref() == Some(&digest));
    let made = made.ok_or_else(|| Problem::conflict("request_key_taken", KEY_TAKEN))?;
    let view = SavedView::of(made, Some(selections));
    Ok((StatusCode::CREATED, Json(view)))
}

/// Rename, revise, archive or restore a named view
///
/// Supply the current revision and at least one change. Updating filters replaces the full filter set.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/saved-views/{viewId}",
    operation_id = "updateSavedView",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("viewId" = Uuid, Path, description = "The saved view.")
    ),
    request_body = ViewPatch,
    responses((status = 200, description = "Updated view and revision.", body = SavedView))
)]
pub(crate) async fn update_saved_view(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((project, view)): Path<(String, String)>,
    Body(patch): Body<ViewPatch>,
) -> ApiResult<Json<SavedView>> {
    let site = Site::of(&cx, &caller, id(&project)?).await?;
    if patch.is_empty() {
        return Err(Problem::bad_request(NO_CHANGE).into());
    }
    let row = site.view(id(&view)?).await?;
    if i64::from(row.revision) != patch.revision {
        return Err(changed_meanwhile());
    }
    let report = patch.report.unwrap_or(row.report);
    let stored = Filters::stored(&row.filters);
    let filters = Filters::of(report, patch.filters.as_ref().unwrap_or(stored.members()))?;
    // A new name or the archive changes no audit, so a view whose audit is gone takes them too.
    let selections = if patch.report.is_some() || patch.filters.is_some() {
        site.selections(&filters).await?
    } else {
        site.still_there(&filters).await?
    };
    let now = cx.now();
    let archived_at = match patch.archived {
        None => row.archived_at,
        Some(true) => row.archived_at.or(Some(now)),
        Some(false) => None,
    };
    let change = Changed {
        name: patch.name.unwrap_or_else(|| row.name.clone()),
        report,
        filters: filters.value(),
        archived_at,
        at: now,
    };
    let txn = cx.txn(&site.scope).await?;
    let changed = saved::change(&txn, &row, change).await?;
    let changed = changed.ok_or_else(changed_meanwhile)?;
    txn.commit().await?;
    Ok(Json(SavedView::of(changed, Some(selections))))
}

fn changed_meanwhile() -> ApiError {
    Problem::conflict("view_changed", CHANGED).into()
}

/// A project of the caller, and how to ask about it.
struct Site<'a> {
    cx: &'a ModuleContext,
    caller: &'a Principal,
    scope: TenantScope,
    project: Uuid,
}

impl<'a> Site<'a> {
    async fn of(cx: &'a ModuleContext, caller: &'a Principal, project: Uuid) -> ApiResult<Self> {
        let scope = TenantScope::of(caller);
        let call = cx.call(&caller.workspace);
        source::project(cx, &scope, &call, ProjectId(project)).await??;
        Ok(Self {
            cx,
            caller,
            scope,
            project,
        })
    }

    async fn view(&self, view: Uuid) -> ApiResult<view::Model> {
        let txn = self.cx.txn(&self.scope).await?;
        let row = saved::find(&txn, self.project, view).await?;
        txn.rollback().await?;
        row.ok_or_else(|| Problem::not_found(NOT_FOUND).into())
    }

    /// The baseline and the current audit these filters select, each only while it is there.
    async fn audits(&self, filters: &Filters) -> ApiResult<[Option<CompletedAudit>; 2]> {
        let selected = [filters.baseline(), filters.current()];
        let audits: Vec<Uuid> = selected.into_iter().flatten().collect();
        if audits.is_empty() {
            return Ok([None, None]);
        }
        let history = match self.cx.service::<dyn AuditHistory>(&self.scope).await {
            Err(Unavailable::NotInstalled | Unavailable::SwitchedOff) => return Ok([None, None]),
            found => found?,
        };
        let asked = AuditsAsked {
            project: ProjectId(self.project),
            audits,
        };
        let call = self.cx.call(&self.caller.workspace);
        let found = history.completed(&call, asked).await?;
        Ok(selected.map(|id| found.iter().find(|audit| Some(audit.id) == id).cloned()))
    }

    /// What is left of the audits a kept view selects.
    async fn still_there(&self, filters: &Filters) -> ApiResult<Selections> {
        Ok(self.audits(filters).await?.into())
    }

    /// The audits new filters select. Each has to be a completed audit of the project, and two have to be comparable.
    async fn selections(&self, filters: &Filters) -> ApiResult<Selections> {
        let found = self.audits(filters).await?;
        let selected = [filters.baseline(), filters.current()];
        let is_missing =
            |(id, audit): (&Option<Uuid>, &Option<CompletedAudit>)| id.is_some() && audit.is_none();
        if selected.iter().zip(&found).any(is_missing) {
            return Err(Problem::not_found(NO_AUDIT).into());
        }
        if let [Some(baseline), Some(current)] = &found
            && !are_comparable(baseline, current)
        {
            return Err(Problem::bad_request(NOT_COMPARABLE).into());
        }
        Ok(found.into())
    }
}

/// Whether the first is older, to the millisecond a reader sees, and both covered the same.
fn are_comparable(baseline: &CompletedAudit, current: &CompletedAudit) -> bool {
    let milliseconds = |at: OffsetDateTime| at.unix_timestamp_nanos() / 1_000_000;
    milliseconds(baseline.created_at) < milliseconds(current.created_at)
        && baseline.scope == current.scope
}
