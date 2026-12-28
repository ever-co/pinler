// SPDX-License-Identifier: Apache-2.0
//! The read-only link to a project's results report, for someone outside the workspace such as a client.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::{Caller, Principal};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, Body, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use ever_pinler_projects_api::{ProjectId, Projects};
use ever_pinler_submissions_api::ProductProfile;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::report::report_lines;
use super::summary::{OwnSiteView, own_site};
use super::{Opened, open};
use crate::links::{
    self, DEFAULT_SHARE_HOURS, LONGEST_SHARE_HOURS, NewLink, REPORT, REPORT_UNAVAILABLE,
};
use crate::profiles;
use crate::report::ReportLine;
use crate::tables::kinds::LinkUse;
use crate::views::ProductLine;

/// The sentence of a project without a profile.
const NO_PROFILE: &str = "Save the product profile before sharing its report.";

pub(crate) fn status_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_submission_report_share"))
        .no_outside_text()
        .description("Say whether a read-only link to the results report is live, and until when.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn share_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("share_submission_report"))
        .undone_by(Undo::by(ToolName::from_static("revoke_submission_report_share")))
        .no_outside_text()
        .description("Issue a read-only link to the results report for someone outside the workspace, such as a client. It returns a token shown only once; the link is the workspace address followed by /shared/submissions/{projectId}#{token}. Whoever holds it reads the product name, kind and summary, the figures read on the product site and every report line until it expires after hours (default 168, at most 720). A new link replaces the previous one. Ask the person first and give the link only to the reader they name. A program with a key is always refused: the person then makes the link in Pinler.")
        .hints(ToolHints::writes().destructive(false).idempotent(false).open_world(false))
        .rename(Member::path("id"), "projectId")
        .differs(
            "hours",
            "The default of 168 hours stands in the schema now; without hours the link lasts a week as before.",
        )
        .a_person_decides(
            Decision::new("Makes a link to the results report. Whoever holds it reads the report for a week, or for the hours below, and an earlier link stops working.")
                .read_by(ToolName::from_static("get_product_profile"))
                .shows("Product", "name")
                .shows("Hours", "input.hours"),
        )
}

pub(crate) fn revoke_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("revoke_submission_report_share"))
        .no_outside_text()
        .description("Stop the read-only link to the results report at once.")
        .hints(
            ToolHints::writes()
                .destructive(true)
                .idempotent(true)
                .open_world(false),
        )
        .rename(Member::path("id"), "projectId")
}

/// Whether a read-only link to the report works, and until when.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SubmissionReportShare)]
pub(crate) struct ShareView {
    shared: bool,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    #[schema(required = true)]
    expires_at: Option<OffsetDateTime>,
}

impl ShareView {
    const OFF: Self = Self {
        shared: false,
        expires_at: None,
    };
}

/// How long the new link works.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = SubmissionReportShareInput)]
pub(crate) struct ShareInput {
    #[schema(nullable = false, minimum = 1, maximum = 720, default = 168)]
    hours: Option<u32>,
}

/// A new link: its token, shown this once, and when it stops working.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = IssuedSubmissionReportShare)]
pub(crate) struct IssuedView {
    /// Shown once.
    #[schema(pattern = "^pssr_[A-Za-z0-9_-]{43}$")]
    token: String,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    expires_at: OffsetDateTime,
}

/// The report as someone outside the workspace reads it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SharedSubmissionReport)]
pub(crate) struct SharedReportView {
    product: ProductLine,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    expires_at: OffsetDateTime,
    entries: Vec<ReportLine>,
    /// The product site figures before the first entry went out and now, as the workspace summary gives them. Null
    /// when the project has no site address.
    #[schema(required = true)]
    own_site: Option<OwnSiteView>,
}

/// Say whether a read-only link to the report is live, and until when
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/submissions/report/share",
    operation_id = "getSubmissionReportShare",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = ShareView))
)]
pub(crate) async fn get_submission_report_share(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ShareView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    profile_of(&txn, project).await?;
    let found = links::find(&txn, project, LinkUse::Report).await?;
    txn.rollback().await?;
    let current = found.filter(|row| links::is_current(row, cx.now()));
    let view = current.map_or(ShareView::OFF, |row| ShareView {
        shared: true,
        expires_at: row.expires_at,
    });
    Ok(Json(view))
}

/// Issue a read-only link to the results report
///
/// Returns a token shown only once; Pinler keeps a hash of it. Anyone holding it reads the product's name, kind and
/// summary, the figures read on the product's site and the report lines until it expires (default 168 hours, at most
/// 720). A new link replaces the previous one at once. In the web app the link is /shared/submissions/{id}#{token}.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/submissions/report/share",
    operation_id = "shareSubmissionReport",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = ShareInput,
    responses((status = 201, description = "The token and its expiry.", body = IssuedView))
)]
pub(crate) async fn share_submission_report(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<ShareInput>,
) -> ApiResult<(axum::http::StatusCode, Json<IssuedView>)> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    profile_of(&txn, project).await?;
    let made = links::report_token()?;
    let hours = input
        .hours
        .unwrap_or(DEFAULT_SHARE_HOURS)
        .min(LONGEST_SHARE_HOURS);
    let expires_at = links::expiry(cx.now(), hours);
    let new = NewLink {
        kind: LinkUse::Report,
        secret: made.digest,
        expires_at: Some(expires_at),
    };
    links::replace(&cx, &txn, caller.workspace.id, project, new).await?;
    txn.commit().await?;
    let issued = IssuedView {
        token: made.token,
        expires_at,
    };
    Ok((axum::http::StatusCode::CREATED, Json(issued)))
}

/// Stop the read-only link to the report at once
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/submissions/report/share",
    operation_id = "revokeSubmissionReportShare",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = ShareView))
)]
pub(crate) async fn revoke_submission_report_share(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ShareView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    profile_of(&txn, project).await?;
    links::remove(&txn, project, LinkUse::Report).await?;
    txn.commit().await?;
    Ok(Json(ShareView::OFF))
}

/// Read a submissions report with its current share token
///
/// Read by someone outside the workspace: only the product's public description, its site figures and the report
/// lines. A link that is missing, wrong, ended or replaced answers 404 alike.
#[utoipa::path(
    get,
    path = "/v1/shared/submission-reports/{projectId}",
    operation_id = "getSharedSubmissionReport",
    tag = "Submissions",
    params(("projectId" = Uuid, Path, description = "The project."), Paging),
    responses((status = 200, description = "Successful response.", body = SharedReportView))
)]
pub(crate) async fn get_shared_submission_report(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<SharedReportView>> {
    let project = linked_project(&caller, id)?;
    let scope = TenantScope::of(&caller);
    let call = cx.call(&caller.workspace);
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let found = projects.find(&call, project).await?;
    let found = found.map_err(|_| Problem::not_found(REPORT_UNAVAILABLE))?;
    let txn = cx.txn(&scope).await?;
    let profile = profiles::find(&txn, project).await?;
    let link = links::find(&txn, project, LinkUse::Report).await?;
    let current = link.filter(|row| links::is_current(row, cx.now()));
    let (Some(profile), Some(expires_at)) = (profile, current.and_then(|row| row.expires_at))
    else {
        return Err(Problem::not_found(REPORT_UNAVAILABLE).into());
    };
    let entries = report_lines(&cx, &txn, project, paging.into(), None).await?;
    let first_sent_at = super::summary::first_sent_at(&txn, project).await?;
    txn.rollback().await?;
    let website = profile.website_url.as_deref();
    let own_site = own_site(
        &cx,
        &scope,
        &call,
        project,
        website,
        &found.domain,
        first_sent_at,
    )
    .await?;
    Ok(Json(SharedReportView {
        product: ProductLine::of(&profile),
        expires_at,
        entries,
        own_site,
    }))
}

/// The project a report link opens, when it is the one the address names.
fn linked_project(caller: &Principal, id: Uuid) -> ApiResult<ProjectId> {
    match &caller.caller {
        Caller::PublicLink { kind, record } if *kind == REPORT && *record == id => {
            Ok(ProjectId::from(id))
        }
        _ => Err(Problem::not_found(REPORT_UNAVAILABLE).into()),
    }
}

/// The project's profile, which a link needs.
async fn profile_of(txn: &TenantTxn, project: ProjectId) -> ApiResult<ProductProfile> {
    let found = profiles::find(txn, project).await?;
    found.ok_or_else(|| Problem::not_found(NO_PROFILE).into())
}
