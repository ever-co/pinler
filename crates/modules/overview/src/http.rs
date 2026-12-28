// SPDX-License-Identifier: Apache-2.0
//! The two operations: a project day by day, and every project side by side.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::contract::Call;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiError, ApiResult, ModuleRouter, OperationPolicy, Path, Query, routes};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_projects_api::{MAX_PAGE, Project, ProjectId, ProjectPage, Projects};
use ever_pinler_workspaces_api::KeyScope;
use futures_util::future::join3;
use serde::Deserialize;
use serde_json::json;
use utoipa::IntoParams;
use utoipa::openapi::schema::{Object, ObjectBuilder, Type};
use uuid::Uuid;

use crate::days::{Period, Settings};
use crate::sources::Sources;
use crate::views::{Day, Portfolio, PortfolioProject, Positions, ProjectOverview, Totals, shares};

/// The lengths of a period.
const LENGTHS: [u16; 3] = [7, 30, 90];
/// The length nobody chose.
const USUAL_LENGTH: u16 = 30;

/// Both are for every member of the workspace, for whoever looks at the demo, and for a key that reads, as the other
/// pages of a project are.
pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    let readers = AccessRule::signed_in()
        .integration(KeyScope::Read.name())
        .browser_too();
    ModuleRouter::new()
        .route(
            routes!(read_project_overview),
            OperationPolicy::new(readers.clone(), overview_tool()),
        )
        .route(
            routes!(read_portfolio),
            OperationPolicy::new(readers, portfolio_tool()),
        )
}

fn overview_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_project_overview"))
        .description("Read how a project is found over the last 7, 30 or 90 days: search clicks, impressions and average position, answers that name it and who shares them, and where its tracked keywords stand, day by day beside the period before. A value nobody measured is null.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

fn portfolio_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_portfolio"))
        .no_outside_text()
        .description("Compare every project of the workspace over the last 7, 30 or 90 days: search clicks, impressions and average position, answers that name each one, and its tracked keywords in positions 1 to 10. A value nobody measured is null.")
        .hints(ToolHints::reads())
}

fn lengths() -> Object {
    ObjectBuilder::new()
        .schema_type(Type::Integer)
        .enum_values(Some(LENGTHS))
        .default(Some(json!(USUAL_LENGTH)))
        .build()
}

/// How far back to look.
#[derive(Debug, Clone, Copy, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct PeriodQuery {
    /// How many days, up to yesterday: 7, 30 or 90.
    #[serde(default)]
    #[param(required = false, schema_with = lengths)]
    days: Option<u16>,
}

impl PeriodQuery {
    /// One of [`LENGTHS`]: the host refuses any other before the handler runs, as the description of the operation says.
    fn length(self) -> u16 {
        self.days.unwrap_or(USUAL_LENGTH)
    }
}

/// What every request needs: the workspace, a call in it, and the days it is about.
struct Asked {
    scope: TenantScope,
    call: Call,
    period: Period,
}

impl Asked {
    async fn of(cx: &ModuleContext, caller: &Principal, query: PeriodQuery) -> ApiResult<Self> {
        let scope = TenantScope::of(caller);
        let settings: Settings = cx.settings(&scope).await?;
        let period = Period::ending_before(cx.now(), query.length(), settings.zone());
        let period = period.ok_or_else(|| {
            let refused =
                Problem::unavailable("no_calendar", "The days of the period are unknown.");
            ApiError::from(refused).log("the clock is outside the calendar")
        })?;
        Ok(Self {
            scope,
            call: cx.call(&caller.workspace),
            period,
        })
    }

    const fn sources<'a>(&'a self, cx: &'a ModuleContext) -> Sources<'a> {
        Sources {
            cx,
            scope: &self.scope,
            call: &self.call,
        }
    }
}

/// Read how a project is found
///
/// The measurements of a project over a period up to yesterday, day by day, beside the same number of days before it.
/// A value nobody measured is null, and so is every value of a part that is off, not set up or not reachable.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/overview",
    operation_id = "readProjectOverview",
    params(("id" = Uuid, Path, description = "The project."), PeriodQuery),
    responses((status = 200, description = "The period and the one before it.", body = ProjectOverview))
)]
pub(crate) async fn read_project_overview(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
    Query(query): Query<PeriodQuery>,
) -> ApiResult<Json<ProjectOverview>> {
    let asked = Asked::of(&cx, &caller, query).await?;
    let projects = cx.service::<dyn Projects>(&asked.scope).await?;
    let found = projects
        .find(&asked.call, ProjectId::from(project))
        .await??;
    let overview = overview_of(&asked.sources(&cx), found.id, asked.period.clone()).await;
    Ok(Json(overview))
}

pub(crate) async fn overview_of(
    sources: &Sources<'_>,
    id: ProjectId,
    period: Period,
) -> ProjectOverview {
    let one = [id];
    let days = period.each_span();
    let ranked = days.get(period.count()..).unwrap_or_default().to_vec();
    // The sums are asked for beside the days: an average of rounded averages would differ from the page of the source.
    let search = async {
        let of_days = sources.search(&one, period.each_day()).await;
        (of_days, sources.search(&one, period.both()).await)
    };
    let answers = async {
        let both = period.both_spans();
        let now = both.last().copied();
        let of_days = sources.answers(&one, days).await;
        let sums = sources.answers(&one, both).await;
        let companies = match now {
            Some(now) => sources.companies(id, now).await,
            None => None,
        };
        (of_days, sums, companies)
    };
    let ranks = sources.ranks(&one, ranked);
    let ((search, search_sums), (answers, answer_sums, companies), ranks) =
        join3(search, answers, ranks).await;
    let measured = period.dates().enumerate().map(|(place, date)| {
        Day::of(
            date,
            Totals::of(search.at(id, place), answers.at(id, place)),
        )
    });
    let mut measured: Vec<Option<Day>> = measured.collect();
    let now = measured.split_off(period.count());
    let positions = period.dates().skip(period.count()).enumerate();
    let positions = positions
        .filter_map(|(place, date)| Some(Positions::of(date, ranks.at(id, place)?)))
        .collect();
    let sums = |place| Totals::of(search_sums.at(id, place), answer_sums.at(id, place));
    ProjectOverview {
        from: period.from,
        to: period.to,
        days: now.into_iter().flatten().collect(),
        now: sums(1),
        before: sums(0),
        before_days: measured.into_iter().flatten().collect(),
        positions,
        answers: companies.and_then(shares),
        time_zone: period.zone.name,
    }
}

/// Compare the projects of the workspace
///
/// The main measurements of every project of the workspace over a period up to yesterday, beside the same number of
/// days before it. A value nobody measured is null.
#[utoipa::path(
    get,
    path = "/v1/portfolio",
    operation_id = "readPortfolio",
    params(PeriodQuery),
    responses((status = 200, description = "Every project, the newest first.", body = Portfolio))
)]
pub(crate) async fn read_portfolio(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Query(query): Query<PeriodQuery>,
) -> ApiResult<Json<Portfolio>> {
    let asked = Asked::of(&cx, &caller, query).await?;
    let registry = cx.service::<dyn Projects>(&asked.scope).await?;
    let sources = asked.sources(&cx);
    let mut projects = Vec::new();
    loop {
        let page = ProjectPage {
            limit: MAX_PAGE,
            offset: projects.len() as u64,
        };
        let found = registry.list(&asked.call, page).await?;
        let is_last = (found.len() as u64) < MAX_PAGE;
        projects.extend(side_by_side(&sources, &asked.period, found).await);
        if is_last {
            break;
        }
    }
    Ok(Json(Portfolio {
        from: asked.period.from,
        to: asked.period.to,
        projects,
        time_zone: asked.period.zone.name,
    }))
}

/// The lines of a page of projects. Each source is asked once for all of them.
async fn side_by_side(
    sources: &Sources<'_>,
    period: &Period,
    projects: Vec<Project>,
) -> Vec<PortfolioProject> {
    if projects.is_empty() {
        return Vec::new();
    }
    let ids: Vec<ProjectId> = projects.iter().map(|project| project.id).collect();
    let both = period.both_spans();
    let now = both.last().copied().into_iter().collect();
    let (search, answers, ranks) = join3(
        sources.search(&ids, period.both()),
        sources.answers(&ids, both),
        sources.ranks(&ids, now),
    )
    .await;
    let lines = projects.into_iter().map(|project| {
        let id = project.id;
        let sums = |place| Totals::of(search.at(id, place), answers.at(id, place));
        let ranked = ranks.at(id, 0);
        PortfolioProject {
            project_id: id.0,
            name: project.name,
            domain: project.domain,
            now: sums(1),
            before: sums(0),
            keywords: ranked.map(|counts| counts.keywords()),
            first_page: ranked.map(|counts| counts.first_page()),
        }
    });
    lines.collect()
}
