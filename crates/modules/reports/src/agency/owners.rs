// SPDX-License-Identifier: Apache-2.0
//! What the agency does: its reports, the invitation code, the sources clients approved, and the link to a report.

use std::collections::BTreeSet;

use axum::Json;
use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::UNAVAILABLE;
use super::coverage::{self, AgencyCoverage, Source};
use super::links::Token;
use super::store;
use super::tables::approval::{self, Dataset};
use super::tables::link::{self, Kind};
use super::tables::report;
use crate::query::{Asked, ListQuery, id};
use crate::source;

const NOT_FOUND: &str = "Agency report was not found.";
const NOT_APPROVED: &str = "Each selected source requires an active approval for this report.";
/// How long an invitation code works.
const INVITATION: Duration = Duration::days(7);
/// How long a link works when nobody says.
const USUAL_HOURS: u32 = 168;

/// The title of a new report.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AgencyTitle {
    #[schema(min_length = 1, max_length = 100, extensions(("x-trim" = json!(true))))]
    title: String,
}

/// Which sources a link shows, and for how long.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct AgencyShareInput {
    /// The approvals of the sources, each once.
    #[schema(min_items = 1, max_items = 20)]
    approval_ids: BTreeSet<Uuid>,
    #[schema(nullable = false, minimum = 1, maximum = 720, default = 168)]
    hours: Option<u32>,
}

/// A report of the agency.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AgencyReport {
    id: Uuid,
    #[schema(min_length = 1, max_length = 100)]
    title: String,
    #[serde(with = "ever_pinler_core::moment")]
    created_at: OffsetDateTime,
    /// When the last invitation code stops working. Null when there is none.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    invite_expires_at: Option<OffsetDateTime>,
    /// When the last link stops working. Null when there is none.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    share_expires_at: Option<OffsetDateTime>,
}

/// A new invitation code.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IssuedAgencyToken {
    /// Shown this once.
    token: String,
    #[serde(with = "ever_pinler_core::moment")]
    expires_at: OffsetDateTime,
}

/// A new link to a report.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct IssuedAgencyShare {
    /// Shown this once.
    token: String,
    #[serde(with = "ever_pinler_core::moment")]
    expires_at: OffsetDateTime,
    /// How many sources it shows.
    #[schema(minimum = 0)]
    sources: usize,
}

/// A code, a link or an approval that ended.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct AgencyRevocation {
    revoked: bool,
}

impl AgencyRevocation {
    pub(crate) const DONE: Self = Self { revoked: true };
}

/// A source of a report: a project that approved it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AgencySource {
    approval_id: Uuid,
    /// The name its project chose for the report.
    #[schema(min_length = 1, max_length = 80)]
    label: String,
    dataset: Dataset,
    #[serde(with = "ever_pinler_core::moment")]
    approved_at: OffsetDateTime,
}

impl From<approval::Model> for AgencySource {
    fn from(row: approval::Model) -> Self {
        Self {
            approval_id: row.id,
            label: row.label,
            dataset: row.dataset,
            approved_at: row.approved_at,
        }
    }
}

/// List agency reports managed by this authorized project
///
/// The newest first, each with the end of its last invitation code and of its last link.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/agency-reports",
    operation_id = "listAgencyReports",
    params(("id" = Uuid, Path, description = "The project."), ListQuery),
    responses((status = 200, description = "Successful response.", body = Vec<AgencyReport>))
)]
pub(crate) async fn list_agency_reports(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<String>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<Vec<AgencyReport>>> {
    let project = id(&project)?;
    let page = Asked::of(raw.as_deref()).groups()?;
    let scope = TenantScope::of(&caller);
    let call = cx.call(&caller.workspace);
    source::project(&cx, &scope, &call, ProjectId(project)).await??;
    let txn = cx.txn(&scope).await?;
    let reports = store::reports(&txn, project, page).await?;
    let ends = store::ends(&txn, &reports).await?;
    txn.rollback().await?;
    let end_of = |report: Uuid, kind| ends.get(&(report, kind)).copied();
    let reports = reports.into_iter().map(|report| AgencyReport {
        invite_expires_at: end_of(report.id, Kind::Invite),
        share_expires_at: end_of(report.id, Kind::Share),
        id: report.id,
        title: report.title,
        created_at: report.created_at,
    });
    Ok(Json(reports.collect()))
}

/// Create a report without any source approvals
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/agency-reports",
    operation_id = "createAgencyReport",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = AgencyTitle,
    responses((status = 201, description = "Successful response.", body = AgencyReport))
)]
pub(crate) async fn create_agency_report(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<String>,
    Body(input): Body<AgencyTitle>,
) -> ApiResult<(StatusCode, Json<AgencyReport>)> {
    let project = id(&project)?;
    let scope = TenantScope::of(&caller);
    let call = cx.call(&caller.workspace);
    source::project(&cx, &scope, &call, ProjectId(project)).await??;
    let report = report::Model {
        workspace_id: caller.workspace.id.uuid(),
        id: cx.ids().next(),
        project_id: project,
        title: input.title.trim().to_owned(),
        created_at: cx.now(),
    };
    let txn = cx.txn(&scope).await?;
    store::add_report(&txn, report.clone()).await?;
    txn.commit().await?;
    let made = AgencyReport {
        id: report.id,
        title: report.title,
        created_at: report.created_at,
        invite_expires_at: None,
        share_expires_at: None,
    };
    Ok((StatusCode::CREATED, Json(made)))
}

/// Issue or replace the seven-day source invitation
///
/// The code is shown once. A project approves sharing with it. The code before it stops working at once, and the
/// approvals given with it stay.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/agency-reports/{reportId}/invitation",
    operation_id = "issueAgencyInvitation",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("reportId" = Uuid, Path, description = "The agency report.")
    ),
    responses((status = 201, description = "Successful response.", body = IssuedAgencyToken))
)]
pub(crate) async fn issue_agency_invitation(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(ids): Path<(String, String)>,
) -> ApiResult<(StatusCode, Json<IssuedAgencyToken>)> {
    let (txn, report) = held(&cx, &caller, both(&ids)?).await?;
    let token = Token::of(Kind::Invite)?;
    let ends_at = cx.now() + INVITATION;
    let link = link_to(&report, Kind::Invite, token.digest, ends_at);
    store::put_link(&txn, link).await?;
    txn.commit().await?;
    let issued = IssuedAgencyToken {
        token: token.text,
        expires_at: ends_at,
    };
    Ok((StatusCode::CREATED, Json(issued)))
}

/// Withdraw the ability to accept new approvals with the current invitation
///
/// The code stops working at once. The approvals given with it stay.
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/agency-reports/{reportId}/invitation",
    operation_id = "revokeAgencyInvitation",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("reportId" = Uuid, Path, description = "The agency report.")
    ),
    responses((status = 200, description = "Successful response.", body = AgencyRevocation))
)]
pub(crate) async fn revoke_agency_invitation(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(ids): Path<(String, String)>,
) -> ApiResult<Json<AgencyRevocation>> {
    let (txn, report) = held(&cx, &caller, both(&ids)?).await?;
    store::remove_link(&txn, report.id, Kind::Invite).await?;
    txn.commit().await?;
    Ok(Json(AgencyRevocation::DONE))
}

/// List active, individually approved sources for this report
///
/// By the time of the approval. A source whose project withdrew it, or went to another workspace, is not there.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/agency-reports/{reportId}/sources",
    operation_id = "listAgencySources",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("reportId" = Uuid, Path, description = "The agency report."),
        ListQuery
    ),
    responses((status = 200, description = "Successful response.", body = Vec<AgencySource>))
)]
pub(crate) async fn list_agency_sources(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(ids): Path<(String, String)>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<Vec<AgencySource>>> {
    let ids = both(&ids)?;
    let page = Asked::of(raw.as_deref()).groups()?;
    let found = Found::read(&cx, &caller, ids, NOT_FOUND).await?;
    let sources = page.of(found.sources).into_iter();
    Ok(Json(sources.map(|source| source.approval.into()).collect()))
}

/// Issue a time-limited bearer link for explicitly selected active approval IDs
///
/// The token is shown once. Its holder reads the counts of these sources, and nothing else, until it ends (after 168
/// hours when nobody says, at most 720). The link before it stops working at once. A source that is withdrawn later
/// leaves the link, and one approved later is not in it.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/agency-reports/{reportId}/share",
    operation_id = "issueAgencyShare",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("reportId" = Uuid, Path, description = "The agency report.")
    ),
    request_body = AgencyShareInput,
    responses((status = 201, description = "Successful response.", body = IssuedAgencyShare))
)]
pub(crate) async fn issue_agency_share(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(ids): Path<(String, String)>,
    Body(input): Body<AgencyShareInput>,
) -> ApiResult<(StatusCode, Json<IssuedAgencyShare>)> {
    let ids = both(&ids)?;
    let found = Found::read(&cx, &caller, ids, NOT_FOUND).await?;
    let live: BTreeSet<_> = found.sources.iter().map(|one| one.approval.id).collect();
    let chosen = input.approval_ids;
    if !chosen.is_subset(&live) {
        return Err(Problem::bad_request(NOT_APPROVED).into());
    }
    let hours = input.hours.unwrap_or(USUAL_HOURS);
    let ends_at = cx.now() + Duration::hours(i64::from(hours));
    let token = Token::of(Kind::Share)?;
    let (txn, report) = held(&cx, &caller, ids).await?;
    let link = link_to(&report, Kind::Share, token.digest, ends_at);
    store::put_link(&txn, link).await?;
    store::choose(&txn, report.id, &chosen).await?;
    txn.commit().await?;
    let issued = IssuedAgencyShare {
        token: token.text,
        expires_at: ends_at,
        sources: chosen.len(),
    };
    Ok((StatusCode::CREATED, Json(issued)))
}

/// Revoke the live link for this report
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/agency-reports/{reportId}/share",
    operation_id = "revokeAgencyShare",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("reportId" = Uuid, Path, description = "The agency report.")
    ),
    responses((status = 200, description = "Successful response.", body = AgencyRevocation))
)]
pub(crate) async fn revoke_agency_share(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(ids): Path<(String, String)>,
) -> ApiResult<Json<AgencyRevocation>> {
    let (txn, report) = held(&cx, &caller, both(&ids)?).await?;
    store::remove_link(&txn, report.id, Kind::Share).await?;
    store::choose(&txn, report.id, &BTreeSet::new()).await?;
    txn.commit().await?;
    Ok(Json(AgencyRevocation::DONE))
}

/// Read aggregate coverage for active project approvals
///
/// How the answers of all the sources fall in the eight buckets, and a page of the sources by label with the counts of
/// each.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/agency-reports/{reportId}/summary",
    operation_id = "getAgencyCoverage",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("reportId" = Uuid, Path, description = "The agency report."),
        ListQuery
    ),
    responses((status = 200, description = "Successful response.", body = AgencyCoverage))
)]
pub(crate) async fn get_agency_coverage(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(ids): Path<(String, String)>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<AgencyCoverage>> {
    let ids = both(&ids)?;
    let page = Asked::of(raw.as_deref()).groups()?;
    let found = Found::read(&cx, &caller, ids, UNAVAILABLE).await?;
    let (scope, call) = (TenantScope::of(&caller), cx.call(&caller.workspace));
    let title = found.report.title;
    let coverage = coverage::coverage(&cx, &scope, &call, title, found.sources, page);
    Ok(Json(coverage.await?))
}

/// The ids of a project and of what is asked of it.
fn both(ids: &(String, String)) -> Result<(Uuid, Uuid), Problem> {
    Ok((id(&ids.0)?, id(&ids.1)?))
}

fn link_to(
    report: &report::Model,
    kind: Kind,
    digest: String,
    ends_at: OffsetDateTime,
) -> link::Model {
    link::Model {
        report_id: report.id,
        kind,
        workspace_id: report.workspace_id,
        digest,
        ends_at,
    }
}

/// A report of the caller's project, held until the transaction ends, so two changes of its links take turns.
async fn held(
    cx: &ModuleContext,
    caller: &Principal,
    (project, report): (Uuid, Uuid),
) -> ApiResult<(TenantTxn, report::Model)> {
    let scope = TenantScope::of(caller);
    let call = cx.call(&caller.workspace);
    let found = source::project(cx, &scope, &call, ProjectId(project)).await?;
    found.map_err(|_| Problem::not_found(NOT_FOUND))?;
    let txn = cx.txn(&scope).await?;
    let report = store::hold_report(&txn, project, report).await?;
    let report = report.ok_or_else(|| Problem::not_found(NOT_FOUND))?;
    Ok((txn, report))
}

/// A report of the caller's project, with its sources as they are now.
struct Found {
    report: report::Model,
    sources: Vec<Source>,
}

impl Found {
    /// Reads it, or refuses with this sentence.
    async fn read(
        cx: &ModuleContext,
        caller: &Principal,
        (project, report): (Uuid, Uuid),
        missing: &str,
    ) -> ApiResult<Self> {
        let scope = TenantScope::of(caller);
        let call = cx.call(&caller.workspace);
        let found = source::project(cx, &scope, &call, ProjectId(project)).await?;
        found.map_err(|_| Problem::not_found(missing))?;
        let txn = cx.txn(&scope).await?;
        let report = store::report(&txn, report).await?;
        let report = report.filter(|report| report.project_id == project);
        let report = report.ok_or_else(|| Problem::not_found(missing))?;
        let approvals = store::received(&txn, report.id).await?;
        txn.rollback().await?;
        let sources = coverage::sources(cx, &scope, &call, approvals).await?;
        Ok(Self { report, sources })
    }
}
