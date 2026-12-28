// SPDX-License-Identifier: Apache-2.0
//! The two routes of the reports of a project, and the router with those of the saved views and of the agency reports.

use axum::Json;
use axum::extract::{RawQuery, State};
use axum::http::header::CACHE_CONTROL;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::name::ScopeName;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{
    ApiResult, ModuleRouter, OperationPolicy, Path, RequestKey, routes, with_headers,
};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::ToolNote;
use ever_pinler_projects_api::ProjectId;

use crate::agency;
use crate::agents;
use crate::key::is_group_key;
use crate::query::{Asked, INVALID_GROUP, ListQuery, ReportQuery, id};
use crate::reading;
use crate::saved_views;
use crate::source;
use crate::views::{ProjectReport, ReportList};

const NO_REPORT: &str = "Report was not found.";
const TOO_MUCH_EVIDENCE: &str = "Select at most 20 evidence records per group.";
/// The most evidence of a group a page holds.
const MOST_EVIDENCE: u64 = 20;
/// No answer of a report is kept anywhere on the way.
const NEVER_KEPT: [(axum::http::HeaderName, &str); 1] = [(CACHE_CONTROL, "private, no-store")];

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    let readers = AccessRule::signed_in()
        .browser_too()
        .integration(ScopeName::from_static("read"));
    let read = |tool| OperationPolicy::new(readers.clone(), tool);
    ModuleRouter::new()
        .route(
            with_headers(routes!(list_project_reports), NEVER_KEPT),
            read(agents::list_reports()),
        )
        .route(
            with_headers(routes!(get_project_report), NEVER_KEPT),
            read(agents::get_report()),
        )
        .merge(views(read))
        .merge(agency::router())
}

/// Whoever reads the project reads its views. Saving one takes a person or a key of the workspace.
fn views(read: impl Fn(ToolNote) -> OperationPolicy) -> ModuleRouter<ModuleContext> {
    let write = |tool| OperationPolicy::new(AccessRule::signed_in().browser_too(), tool);
    let once = RequestKey::RecordAnswers { required: false };
    ModuleRouter::new()
        .route(
            routes!(saved_views::list_saved_views),
            read(agents::list_saved_views()),
        )
        .route(
            routes!(saved_views::get_saved_view),
            read(agents::get_saved_view()),
        )
        .route(
            routes!(saved_views::create_saved_view),
            write(agents::create_saved_view()).request_key(once),
        )
        .route(
            routes!(saved_views::update_saved_view),
            write(agents::update_saved_view()),
        )
}

/// List the reports of a project
///
/// The reports this installation has, by id: the one every installation has and those its operator added.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/reports",
    operation_id = "listProjectReports",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ListQuery
    ),
    responses((status = 200, description = "Installed report definitions ordered by ID.", body = ReportList))
)]
pub(crate) async fn list_project_reports(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<String>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<ReportList>> {
    let project = id(&project)?;
    let page = Asked::of(raw.as_deref()).groups()?;
    let scope = TenantScope::of(&caller);
    let call = cx.call(&caller.workspace);
    source::project(&cx, &scope, &call, ProjectId(project)).await??;
    let mut all = source::definitions(&cx)?;
    all.sort_by(|one, other| one.id.cmp(&other.id));
    let total = u64::try_from(all.len()).unwrap_or(u64::MAX);
    Ok(Json(ReportList {
        reports: page.of(all),
        total,
        limit: page.limit,
        offset: page.offset,
    }))
}

/// Read a report of a project
///
/// How many answers of the project fall in each bucket since the first, and a page of the questions the report takes,
/// the ones with the most answers first, each with its newest answers. A group key reads one group alone.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/reports/{reportId}",
    operation_id = "getProjectReport",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("reportId" = String, Path, description = "The report, such as `answer-topic-gaps`."),
        ReportQuery
    ),
    responses((status = 200, description = "All-time project coverage and a page of eligible topics.", body = ProjectReport))
)]
pub(crate) async fn get_project_report(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((project, report)): Path<(String, String)>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<ProjectReport>> {
    let project = id(&project)?;
    let asked = Asked::of(raw.as_deref());
    let (groups, evidence) = (asked.groups()?, asked.evidence()?);
    let scope = TenantScope::of(&caller);
    let call = cx.call(&caller.workspace);
    let found = source::project(&cx, &scope, &call, ProjectId(project)).await??;
    let definitions = source::definitions(&cx)?;
    let definition = definitions.into_iter().find(|one| one.id == report);
    let definition = definition.ok_or_else(|| Problem::not_found(NO_REPORT))?;
    let only = match asked.group() {
        None => None,
        Some(sent) => {
            let sent = sent?;
            if !is_group_key(sent) {
                return Err(Problem::bad_request(INVALID_GROUP).into());
            }
            Some(sent)
        }
    };
    if evidence.limit > MOST_EVIDENCE {
        return Err(Problem::bad_request(TOO_MUCH_EVIDENCE).into());
    }
    let asked = reading::Asked {
        groups,
        evidence,
        only,
    };
    let read = source::read(&cx, &scope, &call, &definition, found, asked).await?;
    Ok(Json(ProjectReport::of(
        project,
        definition,
        (groups, evidence),
        read,
    )))
}
