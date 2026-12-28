// SPDX-License-Identifier: Apache-2.0
//! A campaign copied to other projects of the workspace: the same goal, size, pace and pause, and the destinations the
//! person dropped. Each project gets proposals from its own ranking; approvals stay with the project where the person
//! gave them, because each product's targets are approved on their own.

use std::collections::HashSet;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_submissions_api::no_profile;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::campaign::{Settings, dropped_of, existing, save};
use super::{Opened, open};
use crate::profiles;

/// The most projects one copy reaches.
const MOST_PROJECTS: usize = 20;
const NO_PROJECTS: &str = "Name at least one project to copy the plan to.";
const TOO_MANY: &str = "Copy the plan to at most 20 projects at once.";
const TWICE: &str = "Name each project once.";
const ITSELF: &str = "The plan is already on this project. Name other projects.";

pub(crate) fn copy_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("copy_submission_campaign"))
        .no_outside_text()
        .description("Copy the project's campaign to other projects of the workspace, as the person asked: the same goal, size, pace and pause, and the destinations the person dropped. Each project gets proposals from its own ranking; approvals are not copied, because each product's targets are approved on their own. Every project needs its product profile first. Nothing is prepared or sent.")
        .hints(
            ToolHints::writes()
                .destructive(false)
                .idempotent(true)
                .open_world(false),
        )
        .rename(Member::path("id"), "projectId")
}

/// The projects to copy the campaign to.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = CampaignCopyInput)]
pub(crate) struct CopyInput {
    /// Other projects of the workspace, each once.
    #[schema(min_items = 1, max_items = 20)]
    project_ids: Vec<Uuid>,
}

/// The campaign as it was copied to one project.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CampaignCopy)]
pub(crate) struct CopyView {
    project_id: Uuid,
    /// Destinations the copy proposed from the project's own ranking.
    proposed: u64,
    /// Dropped destinations the project took over.
    dropped: u64,
}

/// The campaign as it was copied to each project, in the order asked.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CampaignCopies)]
pub(crate) struct CopiesView {
    copies: Vec<CopyView>,
}

/// The projects asked for, each once and none of them the source, or the refusal.
fn checked(source: Uuid, asked: &[Uuid]) -> Result<(), Problem> {
    if asked.is_empty() {
        return Err(Problem::bad_request(NO_PROJECTS));
    }
    if asked.len() > MOST_PROJECTS {
        return Err(Problem::bad_request(TOO_MANY));
    }
    let distinct: HashSet<&Uuid> = asked.iter().collect();
    if distinct.len() < asked.len() {
        return Err(Problem::bad_request(TWICE));
    }
    if asked.contains(&source) {
        return Err(Problem::bad_request(ITSELF));
    }
    Ok(())
}

/// Copy the product's campaign to other projects
///
/// Each project gets the same goal, size, pace and pause, and the destinations the person dropped; its proposals come
/// from its own ranking, and its approved and dropped targets stay as they were. Approvals are not copied. Every
/// project needs its product profile; when one lacks it, nothing is copied. Nothing is prepared or sent.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/submission-campaign/copies",
    operation_id = "copySubmissionCampaign",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project whose campaign is copied.")),
    request_body = CopyInput,
    responses((status = 200, description = "Successful response.", body = CopiesView))
)]
pub(crate) async fn copy_submission_campaign(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<CopyInput>,
) -> ApiResult<Json<CopiesView>> {
    checked(id, &input.project_ids)?;
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = existing(&txn, project).await?;
    let drops = dropped_of(&txn, project).await?;
    txn.rollback().await?;
    let settings = Settings::of(&row);
    for other in &input.project_ids {
        let Opened { txn, project } = open(&cx, &caller, *other).await?;
        let profile = profiles::find(&txn, project).await?;
        txn.rollback().await?;
        profile.ok_or_else(no_profile)?;
    }
    let mut copies = Vec::with_capacity(input.project_ids.len());
    for other in input.project_ids {
        let saved = save(&cx, &caller, other, settings, &drops).await?;
        copies.push(CopyView {
            project_id: other,
            proposed: u64::try_from(saved.proposed).unwrap_or(u64::MAX),
            dropped: u64::try_from(saved.carried).unwrap_or(u64::MAX),
        });
    }
    Ok(Json(CopiesView { copies }))
}
