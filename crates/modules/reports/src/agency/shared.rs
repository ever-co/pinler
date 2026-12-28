// SPDX-License-Identifier: Apache-2.0
//! The report as the holder of its link reads it, without an account.

use axum::Json;
use axum::extract::{RawQuery, State};
use ever_pinler_auth::SignedIn;
use ever_pinler_core::principal::{Caller, Principal};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use uuid::Uuid;

use super::coverage::{self, AgencyCoverage};
use super::links::SHARED;
use super::{UNAVAILABLE, store};
use crate::query::{Asked, ListQuery};
use crate::source;

/// Read approved aggregate counts with a current scoped share bearer
///
/// The counts of the sources the link was made for, without those withdrawn since. A link that is missing, wrong,
/// ended or replaced answers 404 alike, and so does the link of a report that is gone.
#[utoipa::path(
    get,
    path = "/v1/shared/agency-reports/{reportId}",
    operation_id = "getSharedAgencyCoverage",
    params(("reportId" = Uuid, Path, description = "The agency report."), ListQuery),
    responses((status = 200, description = "Successful response.", body = AgencyCoverage))
)]
pub(crate) async fn get_shared_agency_coverage(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(report): Path<String>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<AgencyCoverage>> {
    let unavailable = || Problem::not_found(UNAVAILABLE);
    let report = linked(&caller, &report)?;
    let page = Asked::of(raw.as_deref()).groups()?;
    let scope = TenantScope::of(&caller);
    let call = cx.call(&caller.workspace);
    let txn = cx.txn(&scope).await?;
    let is_shared = store::is_shared(&txn, report, cx.now()).await?;
    let found = store::report(&txn, report).await?.filter(|_| is_shared);
    let report = found.ok_or_else(unavailable)?;
    let chosen = store::chosen(&txn, report.id).await?;
    let mut approvals = store::received(&txn, report.id).await?;
    txn.rollback().await?;
    approvals.retain(|approval| chosen.contains(&approval.id));
    let project = source::project(&cx, &scope, &call, ProjectId(report.project_id)).await?;
    project.map_err(|_| unavailable())?;
    let sources = coverage::sources(&cx, &scope, &call, approvals).await?;
    let coverage = coverage::coverage(&cx, &scope, &call, report.title, sources, page);
    Ok(Json(coverage.await?))
}

/// The report the link of the caller opens, when it is the one the address names.
fn linked(caller: &Principal, asked: &str) -> Result<Uuid, Problem> {
    match &caller.caller {
        Caller::PublicLink { kind, record }
            if *kind == SHARED && asked.parse::<Uuid>().is_ok_and(|asked| asked == *record) =>
        {
            Ok(*record)
        }
        _ => Err(Problem::not_found(UNAVAILABLE)),
    }
}
