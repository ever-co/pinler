// SPDX-License-Identifier: Apache-2.0
//! The operations: their addresses, who may call them, and what they answer.

use std::collections::{BTreeMap, HashMap};

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_audit_rule_api::{AuditRules, Rule, RuleBook};
use ever_pinler_auth::SignedIn;
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::contract::Nothing;
use ever_pinler_core::principal::{Principal, WorkspaceKind};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{
    ApiError, ApiResult, Body, ModuleRouter, OperationPolicy, Paging, Path, Query, routes,
};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::Projects;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use sea_orm::{Condition, Order, PaginatorTrait, QueryOrder, QuerySelect};
use url::Url;
use uuid::Uuid;

use crate::crawls::{self, MOST_PAGES, Plan, Refused};
use crate::health::FORMULA;
use crate::ideas::LinkIdea;
use crate::tables::crawl::State as CrawlState;
use crate::tables::issue::Change;
use crate::tables::{crawl, idea, issue, link, page};
use crate::views::{
    CrawlInput, CrawlView, GroupCount, HealthPoint, IdeaFilter, IssueFilter, IssueFix, IssueKey,
    IssueList, IssueRow, LinkRow, PageDetail, PageFilter, PageList, PageOrder, PageRow, RuleView,
    SiteHealth,
};
use crate::{agents, history};

/// What the demo says instead of reading somebody's site.
const NOT_IN_DEMO: &str =
    "The demo does not crawl outside sites. Open your own workspace to audit your site.";
/// The most pages a crawl of a visitor reads. An account reads up to the limit of every crawl.
const MOST_PAGES_OF_VISITOR: u32 = 100;
/// Points of the trend.
const TREND: u64 = 30;

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    let people = AccessRule::signed_in().browser_too();
    let readers = people
        .clone()
        .integration(ever_pinler_core::name::ScopeName::from_static("read"));
    let crawlers = people.not_in_demo(NOT_IN_DEMO);
    let read = |tool| OperationPolicy::new(readers.clone(), tool);
    let write = |tool| OperationPolicy::new(crawlers.clone(), tool);
    ModuleRouter::new()
        .route(routes!(list_crawls), read(agents::list_crawls()))
        .route(routes!(start_crawl), write(agents::start_crawl()))
        .route(routes!(get_crawl), read(agents::get_crawl()))
        .route(routes!(pause_crawl), write(agents::pause_crawl()))
        .route(routes!(resume_crawl), write(agents::resume_crawl()))
        .route(routes!(stop_crawl), write(agents::stop_crawl()))
        .route(routes!(delete_crawl), write(agents::delete_crawl()))
        .route(routes!(list_crawl_pages), read(agents::list_crawl_pages()))
        .route(routes!(get_crawl_page), read(agents::get_crawl_page()))
        .route(
            routes!(list_crawl_issues),
            read(agents::list_crawl_issues()),
        )
        .route(routes!(get_issue_fix), read(agents::get_issue_fix()))
        .route(
            routes!(list_internal_link_ideas),
            read(agents::list_link_ideas()),
        )
        .route(routes!(get_site_health), read(agents::get_site_health()))
        .route(routes!(list_audit_rules), read(agents::list_audit_rules()))
        .route(
            routes!(history::list_audit_history),
            read(agents::list_audit_history()),
        )
        .route(
            routes!(history::get_audit_campaign),
            read(agents::get_audit_campaign()),
        )
        .route(
            routes!(history::compare_audit_history),
            read(agents::compare_audit_findings()),
        )
}

impl From<Refused> for ApiError {
    fn from(refused: Refused) -> Self {
        let sentence = refused.to_string();
        match refused {
            Refused::Plan(_) => Problem::bad_request(sentence).into(),
            Refused::Busy => Problem::conflict("crawl_running", sentence).into(),
            Refused::NotFound => Problem::not_found(sentence).into(),
            Refused::Wrong(_) => Problem::conflict("crawl_state", sentence).into(),
            Refused::Database(error) => error.into(),
        }
    }
}

pub(crate) fn scope_of(caller: &Principal) -> TenantScope {
    TenantScope::of(caller)
}

/// The domain of a project of the caller's workspace.
pub(crate) async fn domain_of(
    cx: &ModuleContext,
    caller: &Principal,
    project: Uuid,
) -> ApiResult<String> {
    let projects = cx.service::<dyn Projects>(&scope_of(caller)).await?;
    let found = projects
        .find(&cx.call(&caller.workspace), project.into())
        .await??;
    Ok(found.domain)
}

async fn crawl_of(txn: &TenantTxn, id: Uuid) -> ApiResult<crawl::Model> {
    let found = crawls::find(txn, id).await?;
    Ok(found.ok_or(Refused::NotFound)?)
}

fn view(row: crawl::Model) -> ApiResult<CrawlView> {
    CrawlView::of(row).ok_or_else(|| Problem::internal().into())
}

/// The plan of a crawl from what a person asked, within the limits of the workspace.
fn plan_of(input: CrawlInput, domain: &str, kind: WorkspaceKind) -> ApiResult<Plan> {
    let home = Url::parse(&format!("https://{domain}/"))
        .map_err(|_| Refused::Plan("The project has no valid domain.".to_owned()))?;
    let start = input.start.unwrap_or(home);
    let host = start.host_str().unwrap_or_default().to_ascii_lowercase();
    let domain = domain.to_ascii_lowercase();
    let on_domain = host == domain || host.ends_with(&format!(".{domain}"));
    if !on_domain {
        return Err(Refused::Plan(format!("The start must be an address of {domain}.")).into());
    }
    let most = if kind == WorkspaceKind::Visitor {
        MOST_PAGES_OF_VISITOR
    } else {
        MOST_PAGES
    };
    let most_pages = input.most_pages.unwrap_or(500).min(most);
    let plan = Plan {
        start,
        most_pages,
        deepest: input.deepest.unwrap_or(20),
        parallel: input.parallel.unwrap_or(2),
        pause_ms: input.pause_ms.unwrap_or(500),
        include: input.include.unwrap_or_default(),
        exclude: input.exclude.unwrap_or_default(),
        reads_sitemaps: input.reads_sitemaps.unwrap_or(true),
        with_names_below: input.with_names_below.unwrap_or(false),
    };
    Ok(plan)
}

/// List the crawls of a project
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/crawls",
    operation_id = "listCrawls",
    params(("id" = Uuid, Path, description = "The project."), Paging),
    responses((status = 200, description = "The crawls, the newest first.", body = Vec<CrawlView>))
)]
async fn list_crawls(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<Vec<CrawlView>>> {
    domain_of(&cx, &caller, id).await?;
    let txn = cx.txn(&scope_of(&caller)).await?;
    let rows = crawls::listed(&txn, Some(id))
        .offset(paging.offset())
        .limit(paging.limit())
        .all(txn.conn())
        .await?;
    Ok(Json(rows.into_iter().filter_map(CrawlView::of).collect()))
}

/// Start a crawl of a project's site
///
/// Reads the rules for crawlers and the sitemaps, then the pages, in rounds that go on after a restart. One crawl of a
/// workspace runs at a time.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/crawls",
    operation_id = "startCrawl",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = CrawlInput,
    responses((status = 201, description = "The crawl, running.", body = CrawlView))
)]
async fn start_crawl(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<CrawlInput>,
) -> ApiResult<(StatusCode, Json<CrawlView>)> {
    let domain = domain_of(&cx, &caller, id).await?;
    let plan = plan_of(input, &domain, caller.workspace.kind)?;
    let txn = cx.txn(&scope_of(&caller)).await?;
    let row = crawls::start(&cx, &txn, Some(id), &plan).await?;
    txn.commit().await?;
    Ok((StatusCode::CREATED, Json(view(row)?)))
}

/// Read one crawl
#[utoipa::path(
    get,
    path = "/v1/crawls/{crawlId}",
    operation_id = "getCrawl",
    params(("crawlId" = Uuid, Path, description = "The crawl.")),
    responses((status = 200, description = "The crawl.", body = CrawlView))
)]
async fn get_crawl(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<CrawlView>> {
    let txn = cx.txn(&scope_of(&caller)).await?;
    Ok(Json(view(crawl_of(&txn, id).await?)?))
}

/// Pause a crawl
///
/// The round that runs ends and writes its pages. Resume goes on where it stopped.
#[utoipa::path(
    post,
    path = "/v1/crawls/{crawlId}/pause",
    operation_id = "pauseCrawl",
    params(("crawlId" = Uuid, Path, description = "The crawl.")),
    responses((status = 200, description = "The crawl, paused.", body = CrawlView))
)]
async fn pause_crawl(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<CrawlView>> {
    let txn = cx.txn(&scope_of(&caller)).await?;
    let row = crawls::pause(&txn, id).await?;
    txn.commit().await?;
    Ok(Json(view(row)?))
}

/// Resume a paused crawl
#[utoipa::path(
    post,
    path = "/v1/crawls/{crawlId}/resume",
    operation_id = "resumeCrawl",
    params(("crawlId" = Uuid, Path, description = "The crawl.")),
    responses((status = 200, description = "The crawl, running again.", body = CrawlView))
)]
async fn resume_crawl(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<CrawlView>> {
    let txn = cx.txn(&scope_of(&caller)).await?;
    let row = crawls::resume(&cx, &txn, id).await?;
    txn.commit().await?;
    Ok(Json(view(row)?))
}

/// Stop a crawl
///
/// No more pages are read. The issues are found for the pages it read, and it ends as stopped.
#[utoipa::path(
    post,
    path = "/v1/crawls/{crawlId}/stop",
    operation_id = "stopCrawl",
    params(("crawlId" = Uuid, Path, description = "The crawl.")),
    responses((status = 200, description = "The crawl, stopping.", body = CrawlView))
)]
async fn stop_crawl(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<CrawlView>> {
    let txn = cx.txn(&scope_of(&caller)).await?;
    let row = crawls::stop(&cx, &txn, id).await?;
    txn.commit().await?;
    Ok(Json(view(row)?))
}

/// Delete a crawl that is over
///
/// Its pages, links and issues go with it. The next crawl is compared with the one before it.
#[utoipa::path(
    delete,
    path = "/v1/crawls/{crawlId}",
    operation_id = "deleteCrawl",
    params(("crawlId" = Uuid, Path, description = "The crawl.")),
    responses((status = 200, description = "The crawl that was deleted.", body = CrawlView))
)]
async fn delete_crawl(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<CrawlView>> {
    let txn = cx.txn(&scope_of(&caller)).await?;
    let row = crawl_of(&txn, id).await?;
    if !row.state.is_over() {
        return Err(Refused::Wrong(crawls::state_name(row.state)).into());
    }
    crawls::delete(&txn, id).await?;
    txn.commit().await?;
    Ok(Json(view(row)?))
}

/// List the pages a crawl read
#[utoipa::path(
    get,
    path = "/v1/crawls/{crawlId}/pages",
    operation_id = "listCrawlPages",
    params(("crawlId" = Uuid, Path, description = "The crawl."), PageFilter, Paging),
    responses((status = 200, description = "The pages that fit, with their number.", body = PageList))
)]
async fn list_crawl_pages(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(filter): Query<PageFilter>,
    Query(paging): Query<Paging<50>>,
) -> ApiResult<Json<PageList>> {
    let txn = cx.txn(&scope_of(&caller)).await?;
    crawl_of(&txn, id).await?;
    let mut select = page::Entity::find()
        .filter(page::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(page::Column::CrawlId.eq(id));
    if let Some(search) = filter.search.filter(|search| !search.is_empty()) {
        let found = Condition::any()
            .add(page::Column::Address.contains(&search))
            .add(page::Column::Title.contains(&search));
        select = select.filter(found);
    }
    if let Some(outcome) = filter.outcome {
        select = select.filter(page::Column::Outcome.eq(outcome));
    }
    if let Some(status) = filter.status {
        select = select.filter(page::Column::Status.eq(status));
    }
    select = match filter.order.unwrap_or_default() {
        PageOrder::Place => select,
        PageOrder::Slowest => select.order_by_desc(page::Column::FirstByteMs),
        PageOrder::FewestWords => select.order_by_asc(page::Column::Words),
        PageOrder::FewestLinksIn => select.order_by_asc(page::Column::LinksIn),
        PageOrder::Deepest => select.order_by_desc(page::Column::Depth),
    };
    let select = select.order_by_asc(page::Column::Place);
    let total = select.clone().count(txn.conn()).await?;
    let rows = select
        .offset(paging.offset())
        .limit(paging.limit())
        .all(txn.conn())
        .await?;
    Ok(Json(PageList {
        total,
        items: rows.into_iter().map(PageRow::from).collect(),
    }))
}

/// Read one page of a crawl with its links and issues
#[utoipa::path(
    get,
    path = "/v1/crawls/{crawlId}/pages/{place}",
    operation_id = "getCrawlPage",
    params(
        ("crawlId" = Uuid, Path, description = "The crawl."),
        ("place" = i32, Path, description = "The place of the page in the crawl.")
    ),
    responses((status = 200, description = "The page, the links on it, the pages that link to it, its issues.", body = PageDetail))
)]
async fn get_crawl_page(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, place)): Path<(Uuid, i32)>,
) -> ApiResult<Json<PageDetail>> {
    let txn = cx.txn(&scope_of(&caller)).await?;
    crawl_of(&txn, id).await?;
    let workspace = txn.scope().workspace().uuid();
    let found = page::Entity::find()
        .filter(page::Column::WorkspaceId.eq(workspace))
        .filter(page::Column::CrawlId.eq(id))
        .filter(page::Column::Place.eq(place))
        .one(txn.conn())
        .await?;
    let found = found.ok_or_else(|| Problem::not_found("Page not found."))?;
    let of_crawl = || {
        link::Entity::find()
            .filter(link::Column::WorkspaceId.eq(workspace))
            .filter(link::Column::CrawlId.eq(id))
    };
    let out = of_crawl()
        .filter(link::Column::FromPlace.eq(place))
        .all(txn.conn())
        .await?;
    let addresses = [found.address.clone(), found.asked.clone()];
    let inward = of_crawl()
        .filter(link::Column::ToAddress.is_in(addresses))
        .all(txn.conn())
        .await?;
    let sources: Vec<i32> = inward.iter().map(|link| link.from_place).collect();
    let from_pages = page::Entity::find()
        .filter(page::Column::WorkspaceId.eq(workspace))
        .filter(page::Column::CrawlId.eq(id))
        .filter(page::Column::Place.is_in(sources))
        .all(txn.conn())
        .await?;
    let address_of: HashMap<i32, String> = from_pages
        .into_iter()
        .map(|page| (page.place, page.address))
        .collect();
    let issues = issue::Entity::find()
        .filter(issue::Column::WorkspaceId.eq(workspace))
        .filter(issue::Column::CrawlId.eq(id))
        .filter(issue::Column::Address.eq(found.address.clone()))
        .filter(issue::Column::Change.ne(Change::Fixed))
        .order_by_asc(issue::Column::Key)
        .all(txn.conn())
        .await?;
    txn.rollback().await?;
    let book = book_of(&cx, &caller).await?;
    let links_out = out.into_iter().map(|link| LinkRow {
        address: link.to_address,
        anchor: link.anchor,
        place: link.place,
        nofollow: link.nofollow,
        inside: link.inside,
    });
    let links_in = inward.into_iter().map(|link| LinkRow {
        address: address_of
            .get(&link.from_place)
            .cloned()
            .unwrap_or_default(),
        anchor: link.anchor,
        place: link.place,
        nofollow: link.nofollow,
        inside: true,
    });
    Ok(Json(PageDetail {
        page: PageRow::from(found),
        links_out: links_out.collect(),
        links_in: links_in.collect(),
        issues: issues
            .into_iter()
            .map(|row| issue_row(row, &book))
            .collect(),
    }))
}

/// Every rule of the sets of rules that are on, by id.
pub(crate) async fn book_of(
    cx: &ModuleContext,
    caller: &Principal,
) -> ApiResult<HashMap<String, Rule>> {
    let rules = cx
        .contributions::<dyn AuditRules>(&scope_of(caller))
        .await?;
    let call = cx.call(&caller.workspace);
    let mut book = HashMap::new();
    for rule in rules.working {
        let RuleBook { rules } = rule.contract.describe(&call, Nothing {}).await?;
        for rule in rules {
            book.entry(rule.id.clone()).or_insert(rule);
        }
    }
    Ok(book)
}

fn issue_row(row: issue::Model, book: &HashMap<String, Rule>) -> IssueRow {
    let rule = book.get(&row.rule);
    IssueRow::of(row, rule)
}

/// List the issues a crawl found
///
/// Each issue names its rule, its page and what was found. Without a filter of the change: the new and open ones.
#[utoipa::path(
    get,
    path = "/v1/crawls/{crawlId}/issues",
    operation_id = "listCrawlIssues",
    params(("crawlId" = Uuid, Path, description = "The crawl."), IssueFilter, Paging),
    responses((status = 200, description = "The issues that fit, errors first, with their number.", body = IssueList))
)]
async fn list_crawl_issues(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(filter): Query<IssueFilter>,
    Query(paging): Query<Paging<50>>,
) -> ApiResult<Json<IssueList>> {
    let book = book_of(&cx, &caller).await?;
    let txn = cx.txn(&scope_of(&caller)).await?;
    crawl_of(&txn, id).await?;
    let mut select = issue::Entity::find()
        .filter(issue::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(issue::Column::CrawlId.eq(id));
    select = match filter.change.as_deref() {
        Some("new") => select.filter(issue::Column::Change.eq(Change::New)),
        Some("open") => select.filter(issue::Column::Change.eq(Change::Open)),
        Some("fixed") => select.filter(issue::Column::Change.eq(Change::Fixed)),
        Some(_) => {
            return Err(Problem::bad_request("The change must be new, open or fixed.").into());
        }
        None => select.filter(issue::Column::Change.ne(Change::Fixed)),
    };
    if let Some(rule) = filter.rule {
        select = select.filter(issue::Column::Rule.eq(rule));
    }
    if let Some(group) = filter.group {
        let rules = book
            .values()
            .filter(|rule| crate::store::name_of(&rule.group) == group);
        let ids: Vec<String> = rules.map(|rule| rule.id.clone()).collect();
        select = select.filter(issue::Column::Rule.is_in(ids));
    }
    if let Some(severity) = filter.severity {
        select = select.filter(issue::Column::Severity.eq(severity));
    }
    if let Some(address) = filter.address {
        select = select.filter(issue::Column::Address.eq(address));
    }
    let worst_first: Expr = Expr::case(issue::Column::Severity.eq("error"), 0)
        .case(issue::Column::Severity.eq("warning"), 1)
        .finally(2)
        .into();
    let select = select
        .order_by(worst_first, Order::Asc)
        .order_by_asc(issue::Column::Key);
    let total = select.clone().count(txn.conn()).await?;
    let rows = select
        .offset(paging.offset())
        .limit(paging.limit())
        .all(txn.conn())
        .await?;
    Ok(Json(IssueList {
        total,
        items: rows.into_iter().map(|row| issue_row(row, &book)).collect(),
    }))
}

/// How to fix one issue
///
/// What the rule says about it, and a ready task for an agent that can change the site.
#[utoipa::path(
    get,
    path = "/v1/crawls/{crawlId}/issues/fix",
    operation_id = "getIssueFix",
    params(("crawlId" = Uuid, Path, description = "The crawl."), IssueKey),
    responses((status = 200, description = "Why it matters, how to fix it, and the task for an agent.", body = IssueFix))
)]
async fn get_issue_fix(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(IssueKey { key }): Query<IssueKey>,
) -> ApiResult<Json<IssueFix>> {
    let book = book_of(&cx, &caller).await?;
    let txn = cx.txn(&scope_of(&caller)).await?;
    crawl_of(&txn, id).await?;
    let found = issue::Entity::find()
        .filter(issue::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(issue::Column::CrawlId.eq(id))
        .filter(issue::Column::Key.eq(key))
        .one(txn.conn())
        .await?;
    let found = found.ok_or_else(|| Problem::not_found("Issue not found."))?;
    let rule = book.get(&found.rule).cloned();
    let rule = rule
        .ok_or_else(|| Problem::not_found("The rule of this issue is off for this workspace."))?;
    let issue = issue_row(found, &book);
    let prompt = crate::fix::prompt(&issue, &rule);
    Ok(Json(IssueFix {
        issue,
        why: rule.why,
        fix: rule.fix,
        prompt,
    }))
}

/// Ideas for links within the site
///
/// For every page that may be shown in search results and that fewer than two pages link to: pages about the same
/// thing, by the words of their titles, that could link to it. They are found when the crawl ends.
#[utoipa::path(
    get,
    path = "/v1/crawls/{crawlId}/link-ideas",
    operation_id = "listInternalLinkIdeas",
    params(("crawlId" = Uuid, Path, description = "The crawl."), IdeaFilter, Paging),
    responses((status = 200, description = "The ideas: the page that could link, the page it could link to, and the words they share.", body = Vec<LinkIdea>))
)]
async fn list_internal_link_ideas(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(filter): Query<IdeaFilter>,
    Query(paging): Query<Paging<100>>,
) -> ApiResult<Json<Vec<LinkIdea>>> {
    let txn = cx.txn(&scope_of(&caller)).await?;
    crawl_of(&txn, id).await?;
    let mut select = idea::Entity::find()
        .filter(idea::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(idea::Column::CrawlId.eq(id));
    if let Some(from) = filter.from {
        select = select.filter(idea::Column::FromAddress.eq(from));
    }
    if let Some(to) = filter.to {
        select = select.filter(idea::Column::ToAddress.eq(to));
    }
    let rows = select
        .order_by_asc(idea::Column::Place)
        .offset(paging.offset())
        .limit(paging.limit())
        .all(txn.conn())
        .await?;
    Ok(Json(
        rows.into_iter().filter_map(LinkIdea::of_row).collect(),
    ))
}

/// Read the health of a project's site
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/site-health",
    operation_id = "getSiteHealth",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The formula, the last crawl, the trend and the issues by group.", body = SiteHealth))
)]
async fn get_site_health(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SiteHealth>> {
    domain_of(&cx, &caller, id).await?;
    let book = book_of(&cx, &caller).await?;
    let txn = cx.txn(&scope_of(&caller)).await?;
    let running = crawls::listed(&txn, Some(id))
        .filter(crawl::Column::State.is_in(crawls::HOLDING))
        .one(txn.conn())
        .await?;
    let ended: Vec<crawl::Model> = crawls::listed(&txn, Some(id))
        .filter(crawl::Column::State.is_in([CrawlState::Done, CrawlState::Stopped]))
        .limit(TREND)
        .all(txn.conn())
        .await?;
    let last = ended.first().cloned();
    let mut groups: BTreeMap<String, GroupCount> = BTreeMap::new();
    if let Some(last) = &last {
        let rows = issue::Entity::find()
            .filter(issue::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
            .filter(issue::Column::CrawlId.eq(last.id))
            .filter(issue::Column::Change.ne(Change::Fixed))
            .select_only()
            .column(issue::Column::Rule)
            .column(issue::Column::Severity)
            .into_tuple::<(String, String)>()
            .all(txn.conn())
            .await?;
        for (rule, severity) in rows {
            let group = book.get(&rule).map_or_else(
                || "other".to_owned(),
                |rule| crate::store::name_of(&rule.group),
            );
            let count = groups.entry(group.clone()).or_insert_with(|| GroupCount {
                group,
                ..GroupCount::default()
            });
            match severity.as_str() {
                "error" => count.errors += 1,
                "warning" => count.warnings += 1,
                _ => count.notices += 1,
            }
        }
    }
    let trend = ended.iter().rev().map(|row| HealthPoint {
        crawl: row.id,
        at: row.ended_at.unwrap_or(row.created_at),
        health: row.health,
        pages: row.pages,
        errors: row.errors,
        warnings: row.warnings,
        notices: row.notices,
    });
    Ok(Json(SiteHealth {
        formula: FORMULA,
        last: last.and_then(CrawlView::of),
        running: running.and_then(CrawlView::of),
        trend: trend.collect(),
        groups: groups.into_values().collect(),
    }))
}

/// List the rules of the site audit
///
/// Every rule of the sets of rules that are on for the workspace: its group, severity, why it matters and how to fix it.
#[utoipa::path(
    get,
    path = "/v1/audit-rules",
    operation_id = "listAuditRules",
    responses((status = 200, description = "The rules, by id.", body = Vec<RuleView>))
)]
async fn list_audit_rules(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
) -> ApiResult<Json<Vec<RuleView>>> {
    let book = book_of(&cx, &caller).await?;
    let mut rules: Vec<RuleView> = book.into_values().map(RuleView::from).collect();
    rules.sort_by(|one, other| one.id.cmp(&other.id));
    Ok(Json(rules))
}
