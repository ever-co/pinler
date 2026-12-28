// SPDX-License-Identifier: Apache-2.0
//! What a client does: it looks at an invitation, approves sharing with the report, and withdraws that again.

use axum::Json;
use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{Hold, HoldProject, ProjectId, Projects};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::owners::{AgencyRevocation, AgencySource};
use super::tables::approval::{self, Dataset};
use super::tables::link::{self, Kind};
use super::{MOST_SOURCES, coverage, links, store};
use crate::query::{ApprovalQuery, Asked, ListQuery, id};
use crate::source;

const NO_INVITATION: &str = "Source invitation is unavailable.";
const NO_APPROVAL: &str = "Project approval was not found.";
const OTHER_LABEL: &str = "Revoke the current approval before changing its shared label.";
const FULL: &str = "This agency report already has 20 approved sources.";

/// The code of an invitation.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AgencyInvitationInput {
    #[schema(write_only, pattern = "^pinv_[A-Za-z0-9_-]{43}$")]
    token: String,
}

/// The yes of a project to share its counts with a report.
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct AgencyApprovalInput {
    /// The report of the invitation.
    report_id: Uuid,
    /// What is shared. Naming it is part of the yes.
    dataset: Dataset,
    #[schema(write_only, pattern = "^pinv_[A-Za-z0-9_-]{43}$")]
    token: String,
    /// What the agency and its readers call the project.
    #[schema(min_length = 1, max_length = 80, extensions(("x-trim" = json!(true))))]
    label: String,
}

/// What an invitation asks a project to share, and with whom.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AgencyInvitation {
    /// The report.
    id: Uuid,
    #[schema(min_length = 1, max_length = 100)]
    title: String,
    /// The site of the agency.
    owner_domain: String,
    dataset: Dataset,
    /// When the code stops working.
    #[serde(with = "ever_pinler_core::moment")]
    expires_at: OffsetDateTime,
}

/// An approval a project gave, and the report it is for.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AgencyProjectApproval {
    approval_id: Uuid,
    #[schema(min_length = 1, max_length = 80)]
    label: String,
    dataset: Dataset,
    #[serde(with = "ever_pinler_core::moment")]
    approved_at: OffsetDateTime,
    report_id: Uuid,
    #[schema(min_length = 1, max_length = 100)]
    report_title: String,
}

/// Review the report title and dataset before approving a source
///
/// Nothing is approved. A code that is wrong, ended or replaced answers 404 alike.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/agency-invitations/preview",
    operation_id = "previewAgencyInvitation",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = AgencyInvitationInput,
    responses((status = 200, description = "Successful response.", body = AgencyInvitation))
)]
pub(crate) async fn preview_agency_invitation(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<String>,
    Body(input): Body<AgencyInvitationInput>,
) -> ApiResult<Json<AgencyInvitation>> {
    let project = id(&project)?;
    let call = cx.call(&caller.workspace);
    source::project(&cx, &TenantScope::of(&caller), &call, ProjectId(project)).await??;
    let invited = Invited::by(&cx, &input.token).await?;
    Ok(Json(AgencyInvitation {
        id: invited.link.report_id,
        title: invited.title,
        owner_domain: invited.domain,
        dataset: Dataset::AnswerCitationEvidence,
        expires_at: invited.link.ends_at,
    }))
}

/// Authorize this project's counts under an explicit shareable label
///
/// The same project with the same label gets the approval it gave before. A report takes 20 sources.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/agency-approvals",
    operation_id = "approveAgencySource",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = AgencyApprovalInput,
    responses((status = 201, description = "Successful response.", body = AgencySource))
)]
pub(crate) async fn approve_agency_source(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<String>,
    Body(input): Body<AgencyApprovalInput>,
) -> ApiResult<(StatusCode, Json<AgencySource>)> {
    let project = ProjectId(id(&project)?);
    let scope = TenantScope::of(&caller);
    let call = cx.call(&caller.workspace);
    source::project(&cx, &scope, &call, project).await??;
    let unavailable = || Problem::not_found(NO_INVITATION);
    let invited = Invited::by(&cx, &input.token).await?;
    if invited.link.report_id != input.report_id {
        return Err(unavailable().into());
    }

    let projects = cx.service::<dyn Projects>(&scope).await?;
    let txn = cx.txn(&scope).await?;
    let held = HoldProject {
        id: project,
        hold: Hold::Shared,
    };
    projects.hold(&call, &txn, held).await??;
    let invitation = store::hold_invitation(&txn, &invited.link.digest, cx.now()).await?;
    let invitation = invitation.ok_or_else(unavailable)?;
    let mut others = store::approvals_of(&txn, &invitation).await?;
    let own = others.extract_if(.., |one| one.project_id == project.uuid());
    let label = input.label.trim();
    for before in own.collect::<Vec<_>>() {
        if before.workspace_id != caller.workspace.id.uuid() {
            store::end(&txn, &before, cx.now()).await?;
            continue;
        }
        if before.label != label {
            return Err(Problem::conflict("approval_label_differs", OTHER_LABEL).into());
        }
        return Ok((StatusCode::CREATED, Json(before.into())));
    }
    if others.len() >= MOST_SOURCES {
        let live = coverage::sources(&cx, &scope, &call, others).await?;
        if live.len() >= MOST_SOURCES {
            return Err(Problem::conflict("agency_report_full", FULL).into());
        }
    }
    let approval = approval::Model {
        id: cx.ids().next(),
        report_id: invitation.report_id,
        report_workspace_id: invitation.workspace_id,
        report_title: invited.title,
        project_id: project.uuid(),
        workspace_id: caller.workspace.id.uuid(),
        dataset: input.dataset,
        label: label.to_owned(),
        approved_at: cx.now(),
        withdrawn_at: None,
    };
    store::approve(&txn, approval.clone()).await?;
    txn.commit().await?;
    Ok((StatusCode::CREATED, Json(approval.into())))
}

/// Read active approvals issued by this project
///
/// By the time of the approval, each with the report it is for.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/agency-approvals",
    operation_id = "listProjectAgencyApprovals",
    params(("id" = Uuid, Path, description = "The project."), ApprovalQuery, ListQuery),
    responses((status = 200, description = "Successful response.", body = Vec<AgencyProjectApproval>))
)]
pub(crate) async fn list_project_agency_approvals(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<String>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<Vec<AgencyProjectApproval>>> {
    let project = id(&project)?;
    let asked = Asked::of(raw.as_deref());
    let (page, only) = (asked.groups()?, asked.approval()?);
    let scope = TenantScope::of(&caller);
    let call = cx.call(&caller.workspace);
    source::project(&cx, &scope, &call, ProjectId(project)).await??;
    let txn = cx.txn(&scope).await?;
    let given = store::given(&txn, project, page, only).await?;
    txn.rollback().await?;
    let approvals = given.into_iter().map(|row| AgencyProjectApproval {
        approval_id: row.id,
        label: row.label,
        dataset: row.dataset,
        approved_at: row.approved_at,
        report_id: row.report_id,
        report_title: row.report_title,
    });
    Ok(Json(approvals.collect()))
}

/// Revoke this project's approval and remove its counts from live reports
///
/// At once, also from the links that show it. A new approval is a new source: a link made before does not show it.
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/agency-approvals/{approvalId}",
    operation_id = "withdrawAgencyApproval",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("approvalId" = Uuid, Path, description = "The approval.")
    ),
    responses((status = 200, description = "Successful response.", body = AgencyRevocation))
)]
pub(crate) async fn withdraw_agency_approval(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((project, approval)): Path<(String, String)>,
) -> ApiResult<Json<AgencyRevocation>> {
    let (project, approval) = (id(&project)?, id(&approval)?);
    let scope = TenantScope::of(&caller);
    let call = cx.call(&caller.workspace);
    source::project(&cx, &scope, &call, ProjectId(project)).await??;
    let txn = cx.txn(&scope).await?;
    if !store::withdraw(&txn, project, approval, cx.now()).await? {
        return Err(Problem::not_found(NO_APPROVAL).into());
    }
    txn.commit().await?;
    Ok(Json(AgencyRevocation::DONE))
}

/// The report behind an invitation code, as a client may see it before a yes.
struct Invited {
    link: link::Model,
    title: String,
    domain: String,
}

impl Invited {
    /// The title and the site are read in the workspace of the agency. The code is what opens them.
    async fn by(cx: &ModuleContext, code: &str) -> ApiResult<Self> {
        let unavailable = || Problem::not_found(NO_INVITATION);
        let link = links::find(cx, Kind::Invite, code).await?;
        let link = link.ok_or_else(unavailable)?;
        let agency = cx.workspaces().get(WorkspaceId(link.workspace_id)).await?;
        let agency = agency.ok_or_else(unavailable)?;
        let scope = TenantScope::for_workspace(agency.id);
        let txn = cx.txn(&scope).await?;
        let report = store::report(&txn, link.report_id).await?;
        txn.rollback().await?;
        let report = report.ok_or_else(unavailable)?;
        let projects = cx.service::<dyn Projects>(&scope).await?;
        let call = cx.call(&agency);
        let site = projects.find(&call, ProjectId(report.project_id));
        let site = site.await?.map_err(|_| unavailable())?;
        Ok(Self {
            link,
            title: report.title,
            domain: site.domain,
        })
    }
}
