// SPDX-License-Identifier: Apache-2.0
//! One report for all the projects of a workspace: each project's entries by stage and its campaign.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, Paging, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote};
use ever_pinler_projects_api::{Project, ProjectPage, Projects};
use sea_orm::sea_query::{Expr, ExprTrait as _};
use sea_orm::{
    ActiveEnum as _, ColumnTrait as _, DbErr, EntityTrait as _, QueryFilter as _, QuerySelect as _,
};
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use super::destinations::PAGES;
use crate::summary::{Counts, counts};
use crate::tables::kinds::{State as EntryState, TargetState};
use crate::tables::{campaign, entry, target};
use crate::views::words;

pub(crate) fn overview_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_submissions_overview"))
        .no_outside_text()
        .description("Read one report for all the projects of the workspace, the newest project first: each project's entries by stage (prepared, sending, waiting on the person, sent, accepted, listed, closed, open) and its campaign's goal, pace and targets by state, or null without a campaign. For the lines of one project use get_submission_report.")
        .hints(ToolHints::reads())
        .differs("limit", PAGES)
        .differs("offset", PAGES)
}

/// How many entries of a project are in each stage.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SubmissionCounts)]
pub(crate) struct CountsView {
    prepared: u64,
    sending: u64,
    needs_you: u64,
    sent: u64,
    accepted: u64,
    listed: u64,
    closed: u64,
    open: u64,
}

impl CountsView {
    fn of(counts: Counts) -> Self {
        Self {
            prepared: counts.prepared,
            sending: counts.sending,
            needs_you: counts.needs_you,
            sent: counts.sent,
            accepted: counts.accepted,
            listed: counts.listed,
            closed: counts.closed,
            open: counts.open,
        }
    }
}

fn goals() -> utoipa::openapi::Object {
    words(&crate::tables::kinds::Goal::WORDS)
}

fn paces() -> utoipa::openapi::Object {
    words(&["day", "week"])
}

/// A project's campaign in brief.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CampaignBrief)]
pub(crate) struct CampaignBriefView {
    #[schema(schema_with = goals)]
    goal: String,
    size: i32,
    pace_count: i32,
    #[schema(schema_with = paces)]
    pace_per: String,
    paused: bool,
    proposed: u64,
    approved: u64,
    dropped: u64,
}

/// One project in the report for all.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ProjectSubmissions)]
pub(crate) struct ProjectView {
    project_id: Uuid,
    name: String,
    /// The host name of the project's site.
    domain: String,
    entries: CountsView,
    /// Null when the project has no campaign.
    #[schema(required = true)]
    campaign: Option<CampaignBriefView>,
}

/// Read one report for all the projects
///
/// One line per project of the workspace, the newest first: its entries by stage and its campaign in brief. A project
/// without entries counts zero in each stage.
#[utoipa::path(
    get,
    path = "/v1/submissions/overview",
    operation_id = "getSubmissionsOverview",
    tag = "Submissions",
    params(Paging),
    responses((status = 200, description = "Successful response.", body = Vec<ProjectView>))
)]
pub(crate) async fn get_submissions_overview(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<Vec<ProjectView>>> {
    let scope = TenantScope::of(&caller);
    let call = cx.call(&caller.workspace);
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let page = ProjectPage {
        limit: paging.limit(),
        offset: paging.offset(),
    };
    let listed = projects.list(&call, page).await?;
    if listed.is_empty() {
        return Ok(Json(Vec::new()));
    }
    let ids: Vec<Uuid> = listed.iter().map(|project| project.id.uuid()).collect();
    let txn = cx.txn(&scope).await?;
    let mut entries = entry_totals(&txn, &ids).await?;
    let mut targets = target_totals(&txn, &ids).await?;
    let mut campaigns = campaigns_of(&txn, &ids).await?;
    txn.rollback().await?;
    let lines = listed.into_iter().map(|project| {
        let id = project.id.uuid();
        let totals = entries.remove(&id).unwrap_or_default();
        let campaign = campaigns.remove(&id).map(|row| {
            let states = targets.remove(&id).unwrap_or_default();
            brief(&row, &states)
        });
        line(project, &totals, campaign)
    });
    Ok(Json(lines.collect()))
}

fn line(
    project: Project,
    totals: &[(EntryState, u64)],
    campaign: Option<CampaignBriefView>,
) -> ProjectView {
    ProjectView {
        project_id: project.id.uuid(),
        name: project.name,
        domain: project.domain,
        entries: CountsView::of(counts(totals)),
        campaign,
    }
}

fn brief(row: &campaign::Model, states: &[(TargetState, u64)]) -> CampaignBriefView {
    let total = |wanted: TargetState| -> u64 {
        let found = states.iter().filter(|(state, _)| *state == wanted);
        found.map(|(_, count)| count).sum()
    };
    CampaignBriefView {
        goal: row.goal.to_value(),
        size: row.size,
        pace_count: row.pace_count,
        pace_per: row.pace_per.to_value(),
        paused: row.paused,
        proposed: total(TargetState::Proposed),
        approved: total(TargetState::Approved),
        dropped: total(TargetState::Dropped),
    }
}

fn count_of(total: i64) -> u64 {
    u64::try_from(total).unwrap_or_default()
}

/// The number of entries of each project in each state.
async fn entry_totals(
    txn: &TenantTxn,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<(EntryState, u64)>>, DbErr> {
    let rows: Vec<(Uuid, EntryState, i64)> = entry::Entity::find()
        .select_only()
        .column(entry::Column::ProjectId)
        .column(entry::Column::State)
        .column_as(Expr::col(entry::Column::Id).count(), "total")
        .filter(entry::Column::ProjectId.is_in(ids.iter().copied()))
        .group_by(entry::Column::ProjectId)
        .group_by(entry::Column::State)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let mut by_project: HashMap<Uuid, Vec<(EntryState, u64)>> = HashMap::new();
    for (project, state, total) in rows {
        by_project
            .entry(project)
            .or_default()
            .push((state, count_of(total)));
    }
    Ok(by_project)
}

/// The number of campaign targets of each project in each state.
async fn target_totals(
    txn: &TenantTxn,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<(TargetState, u64)>>, DbErr> {
    let rows: Vec<(Uuid, TargetState, i64)> = target::Entity::find()
        .select_only()
        .column(target::Column::ProjectId)
        .column(target::Column::State)
        .column_as(Expr::col(target::Column::Id).count(), "total")
        .filter(target::Column::ProjectId.is_in(ids.iter().copied()))
        .group_by(target::Column::ProjectId)
        .group_by(target::Column::State)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let mut by_project: HashMap<Uuid, Vec<(TargetState, u64)>> = HashMap::new();
    for (project, state, total) in rows {
        by_project
            .entry(project)
            .or_default()
            .push((state, count_of(total)));
    }
    Ok(by_project)
}

/// The campaign of each project that has one.
async fn campaigns_of(
    txn: &TenantTxn,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, campaign::Model>, DbErr> {
    let rows = campaign::Entity::find()
        .filter(campaign::Column::ProjectId.is_in(ids.iter().copied()))
        .all(txn.conn())
        .await?;
    Ok(rows.into_iter().map(|row| (row.project_id, row)).collect())
}
