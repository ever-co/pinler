// SPDX-License-Identifier: Apache-2.0
//! The results report: one line per entry of a project, the oldest first.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_projects_api::ProjectId;
use sea_orm::{
    ColumnTrait as _, DbErr, EntityTrait as _, QueryFilter as _, QueryOrder as _, QuerySelect as _,
};
use uuid::Uuid;

use super::destinations::PAGES;
use super::entries::Shown;
use super::{Opened, open};
use crate::entries::{detail_of, receipt_of};
use crate::report::{ReportDestination, ReportEntry, ReportEvent, ReportLine, report_line};
use crate::tables::kinds::State as EntryState;
use crate::tables::{entry, event};

pub(crate) fn report_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_submission_report"))
        .description("List every entry of the project, oldest first, for a results report: the destination, where the entry stands, the address it was sent or listed at, when it was prepared and first sent, since when it is in its current state, when Pinler last checked it, and for a live listing the link it gives the product and whether search engines may index its page.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
        .differs("limit", PAGES)
        .differs("offset", PAGES)
}

/// List every entry for a results report, oldest first
///
/// One line per entry: the destination, where the entry stands, the address it was sent or listed at, when it was
/// prepared and first sent, since when it is in its current state, and when Pinler last checked it.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/submissions/report",
    operation_id = "getSubmissionReport",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project."), Paging),
    responses((status = 200, description = "Successful response.", body = Vec<ReportLine>))
)]
pub(crate) async fn get_submission_report(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<Vec<ReportLine>>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let lines = report_lines(&cx, &txn, project, paging.into(), None).await?;
    txn.rollback().await?;
    Ok(Json(lines))
}

/// The lines of a project's entries, the oldest first, in one state when one is asked. It reads no access of its own:
/// callers check the workspace, a share link or a badge first.
/// Which lines of a report, in their order: a page an address asks for, or one the server reads itself.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Window {
    pub(crate) limit: u64,
    pub(crate) offset: u64,
}

impl From<Paging> for Window {
    fn from(paging: Paging) -> Self {
        Self {
            limit: paging.limit(),
            offset: paging.offset(),
        }
    }
}

pub(crate) async fn report_lines(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: ProjectId,
    window: Window,
    state: Option<EntryState>,
) -> Result<Vec<ReportLine>, DbErr> {
    let mut query = entry::Entity::find().filter(entry::Column::ProjectId.eq(project.uuid()));
    if let Some(state) = state {
        query = query.filter(entry::Column::State.eq(state));
    }
    let ordered = query
        .order_by_asc(entry::Column::CreatedAt)
        .order_by_asc(entry::Column::Id);
    let rows = ordered
        .limit(window.limit)
        .offset(window.offset)
        .all(txn.conn())
        .await?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let ids = rows.iter().map(|row| row.id);
    let stored = event::Entity::find()
        .filter(event::Column::SubmissionId.is_in(ids))
        .order_by_asc(event::Column::CreatedAt)
        .order_by_asc(event::Column::Id)
        .all(txn.conn())
        .await?;
    let mut by_entry: HashMap<Uuid, Vec<ReportEvent>> = HashMap::new();
    for one in stored {
        let detail = detail_of(&one).as_object().cloned();
        let read = ReportEvent {
            kind: one.kind,
            state: one.state,
            created_at: one.created_at,
            detail,
        };
        by_entry.entry(one.submission_id).or_default().push(read);
    }
    let shown = Shown::new(cx);
    let lines = rows.into_iter().map(|row| {
        let events = by_entry.remove(&row.id).unwrap_or_default();
        let destination = shown
            .playbook(&row.destination_id)
            .map(|playbook| ReportDestination {
                name: playbook.name.clone(),
                kind: playbook.kind.as_str().to_owned(),
                method: playbook.method.as_str().to_owned(),
            });
        let entry = ReportEntry {
            id: row.id.to_string(),
            destination_id: row.destination_id.clone(),
            state: row.state,
            route: row.route.map(crate::entry_views::route_word),
            address: receipt_of(&row).map(|receipt| receipt.url),
            created_at: row.created_at,
            last_checked_at: row.last_checked_at,
        };
        report_line(entry, &events, destination)
    });
    Ok(lines.collect())
}
