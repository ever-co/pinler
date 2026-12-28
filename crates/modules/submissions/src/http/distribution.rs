// SPDX-License-Identifier: Apache-2.0
//! Where a press release goes and where it went live: the news services of the catalog with their rules and prices, for
//! a person to send the approved text on, and the pages the person found it on, each read to see that it carries the
//! release and links to the product, ranked by the referring domains of their sites, with how often the AI answers of
//! the project cited it. Pinler sends no release.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::contract::Call;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_destination_api::Playbook;
use ever_pinler_destinations::handoff::site_host;
use ever_pinler_destinations::listing::{PageState, product_addresses};
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_data_api::{ResearchData, SiteReadingsAsked};
use ever_pinler_text_rules::characters::trim;
use sea_orm::ActiveValue::Set;
use sea_orm::{
    ActiveEnum as _, ActiveModelTrait as _, ColumnTrait as _, DbErr, EntityTrait as _,
    IntoActiveModel as _, PaginatorTrait as _, QueryFilter as _, QueryOrder as _,
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa::openapi::Object;
use uuid::Uuid;

use super::summary::SiteReadingView;
use super::{Opened, open};
use crate::catalogue::destinations;
use crate::cited_pages::{CitationsView, citations_of, cited_pages};
use crate::read::pages;
use crate::summary::Figures;
use crate::tables::kinds::PickupState;
use crate::tables::{pickup, profile, release};
use crate::terms::{PlanView, views};
use crate::views::{generated_texts, word, words};

/// The most pages a release keeps.
const MOST_PICKUPS: u64 = 50;
/// The topic that marks a news service in the catalog.
const OUTLET_TOPIC: &str = "press release";
const NOT_A_PAGE: &str = "Give the page as an https address.";
const ONE_A_PAGE: &str = "This page is followed for the release already.";
const TOO_MANY: &str = "A release keeps at most 50 pages. Stop following one first.";
const NO_RELEASE: &str = "This release does not exist in the project.";
const NOT_HERE: &str = "This page is not followed for the release.";

fn distribution_tool(name: &'static str, description: &'static str, hints: ToolHints) -> ToolNote {
    ToolNote::new(ToolName::from_static(name))
        .description(description)
        .hints(hints)
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn get_tool() -> ToolNote {
    distribution_tool(
        "get_press_distribution",
        "Show where a press release can go and where it went live: the news services of the catalog with their prices, their rules and the page where a person sends a release, and the pages the person found the release on, each with whether it still carries the release, its first link to the product, the referring domains of its site, and how often the AI answers this project recorded in the last 90 days cited it, by which engines and for which questions. Pinler sends no release: the person sends the approved text on the service's own page.",
        ToolHints::reads(),
    )
}

pub(crate) fn add_tool() -> ToolNote {
    distribution_tool(
        "add_press_pickup",
        "Follow a page where the press release went live, given by its https address, and read it once: whether it carries the release, its first link to the product with its rel words, and whether search engines may index it. Ask the person for the address.",
        ToolHints::writes().open_world(true),
    )
    .changes(super::shown::release("Adds a page that carries this press release."))
}

pub(crate) fn check_tool() -> ToolNote {
    distribution_tool(
        "check_press_pickups",
        "Read every page where the press release went live again.",
        ToolHints::writes().idempotent(true).open_world(true),
    )
    .changes(super::shown::release(
        "Reads the pages that carry this press release again.",
    ))
    .body(ToolBody::EmptyObject)
}

pub(crate) fn remove_tool() -> ToolNote {
    distribution_tool(
        "remove_press_pickup",
        "Stop following one page where the press release went live. The page itself stays as it is.",
        ToolHints::writes().destructive(true).idempotent(true),
    )
    .changes(super::shown::pickup("Takes this page off the list."))
}

/// A news service of the catalog that takes press releases.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PressOutlet)]
pub(crate) struct OutletView {
    destination_id: String,
    name: String,
    /// Where a person sends the release.
    url: String,
    #[schema(schema_with = costs)]
    cost: String,
    plans: Vec<PlanView>,
    /// What the service thinks of generated text: allowed, disclose or forbidden.
    #[schema(schema_with = generated_texts)]
    generated_text: String,
    /// The page of its rules.
    #[schema(required = true)]
    rules_url: Option<String>,
    /// What a person has to do, one sentence each.
    checklist: Vec<String>,
}

fn costs() -> Object {
    words(&["free", "freemium", "paid", "unknown"])
}

fn pickup_states() -> Object {
    words(&["live", "missing", "gone", "unreadable"])
}

/// A page where the release went live.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PressPickup)]
pub(crate) struct PickupView {
    id: Uuid,
    /// The host of the page, without www.
    site: String,
    url: String,
    /// live: the page names the product or the headline; missing: it does not; gone: the page is gone; unreadable: the
    /// site did not let the page be read, so a person checks it.
    #[schema(schema_with = pickup_states)]
    state: String,
    /// The page's first link to the website or repository of the product.
    #[schema(required = true)]
    link_href: Option<String>,
    /// The rel words of that link, such as nofollow or sponsored.
    link_rel: Vec<String>,
    /// Whether search engines may index the page. Null until it was read.
    #[schema(required = true)]
    indexable: Option<bool>,
    /// Referring domains of the page's site from the project's newest backlinks run on it. Null when not measured.
    #[schema(required = true)]
    referring_domains: Option<SiteReadingView>,
    /// How often the AI answers this project recorded in the last 90 days cited the page. Null when this installation
    /// keeps no research, and when the answers cited more than 5000 pages and this one is not among the 5000 cited for
    /// the most questions, so that nobody can tell.
    #[schema(required = true)]
    citations: Option<CitationsView>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    checked_at: OffsetDateTime,
}

/// Where a release can go and where it went live.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PressDistribution)]
pub(crate) struct DistributionView {
    /// The news services of the catalog, by name.
    outlets: Vec<OutletView>,
    /// The pages, the site with the most referring domains first.
    pickups: Vec<PickupView>,
}

/// The page to follow.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PressPickupInput)]
pub(crate) struct PickupInput {
    /// The https address of the page that carries the release.
    #[schema(min_length = 12, max_length = 2000, format = Uri)]
    url: String,
}

fn conflict(sentence: &str) -> Problem {
    Problem::conflict("press_pickup_conflict", sentence)
}

/// Whether a destination of the catalog is a news service.
fn is_outlet(playbook: &Playbook) -> bool {
    playbook
        .topics
        .iter()
        .any(|topic| topic.eq_ignore_ascii_case(OUTLET_TOPIC))
}

fn outlet_of(playbook: &Playbook) -> OutletView {
    let send_page = playbook
        .form
        .as_ref()
        .map_or_else(|| playbook.url.clone(), |form| form.url.clone());
    OutletView {
        destination_id: playbook.id.clone(),
        name: playbook.name.clone(),
        url: send_page,
        cost: word(&playbook.cost),
        plans: views(playbook.plans.as_deref()),
        generated_text: word(&playbook.policy.generated_text),
        rules_url: playbook.policy.rules_url.clone(),
        checklist: playbook.policy.checklist.clone(),
    }
}

fn outlets(cx: &ModuleContext) -> Vec<OutletView> {
    let Ok(catalogue) = destinations(cx) else {
        return Vec::new();
    };
    let mut found: Vec<OutletView> = catalogue
        .all()
        .iter()
        .filter(|playbook| is_outlet(playbook))
        .map(outlet_of)
        .collect();
    found.sort_by(|first, second| first.name.cmp(&second.name));
    found
}

/// The release of the project, or not found.
async fn release_of(txn: &TenantTxn, project: ProjectId, id: Uuid) -> ApiResult<release::Model> {
    let found = release::Entity::find_by_id(id)
        .filter(release::Column::ProjectId.eq(project.uuid()))
        .one(txn.conn())
        .await?;
    found.ok_or_else(|| Problem::not_found(NO_RELEASE).into())
}

async fn pickups_of(txn: &TenantTxn, release: Uuid) -> Result<Vec<pickup::Model>, DbErr> {
    pickup::Entity::find()
        .filter(pickup::Column::ReleaseId.eq(release))
        .order_by_asc(pickup::Column::Site)
        .all(txn.conn())
        .await
}

/// The pickups with the referring domains of their sites, the most first. Without the research of the installation
/// no site counts as measured.
async fn ranked(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    project: ProjectId,
    rows: Vec<pickup::Model>,
) -> ApiResult<Vec<PickupView>> {
    let mut sites: Vec<String> = rows.iter().map(|row| row.site.clone()).collect();
    sites.dedup();
    let research = cx.service::<dyn ResearchData>(scope).await.ok();
    let readings = match research {
        Some(research) if !sites.is_empty() => {
            let asked = SiteReadingsAsked {
                project,
                sites,
                until: None,
                own_site: None,
            };
            research.site_readings(call, asked).await??
        }
        _ => Vec::new(),
    };
    let mut views: Vec<(f64, PickupView)> = rows
        .into_iter()
        .map(|row| {
            let figures = Figures::of(readings.clone(), &row.site);
            let domains = figures
                .referring_domains
                .as_ref()
                .and_then(|reading| reading.value.as_f64());
            let view = PickupView {
                id: row.id,
                site: row.site,
                url: row.url,
                state: row.state.to_value(),
                link_href: row.link_href,
                link_rel: row
                    .link_rel
                    .map_or_default(|words| words.split(' ').map(str::to_owned).collect()),
                indexable: row.indexable,
                referring_domains: figures.referring_domains.map(SiteReadingView::of),
                citations: None,
                checked_at: row.checked_at,
            };
            // An unmeasured site comes after every measured one.
            (domains.unwrap_or(-1.0), view)
        })
        .collect();
    views.sort_by(|first, second| second.0.total_cmp(&first.0));
    Ok(views.into_iter().map(|(_, view)| view).collect())
}

/// The same pickups with what the project's AI answers made of each page.
async fn cited(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    project: ProjectId,
    mut pickups: Vec<PickupView>,
) -> ApiResult<Vec<PickupView>> {
    if pickups.is_empty() {
        return Ok(pickups);
    }
    let Ok(research) = cx.service::<dyn ResearchData>(scope).await else {
        return Ok(pickups);
    };
    let pages = cited_pages(research.as_ref(), call, project).await?;
    for pickup in &mut pickups {
        pickup.citations = citations_of(&pickup.url, &pages);
    }
    Ok(pickups)
}

/// What one read of a page found.
#[derive(Debug, Clone)]
struct Read {
    state: PickupState,
    link_href: Option<String>,
    link_rel: Option<String>,
    indexable: Option<bool>,
}

/// The words that tell the page carries the release, and the addresses of the product it may link to.
struct Looked {
    terms: Vec<String>,
    addresses: Vec<String>,
}

async fn looked_for(
    txn: &TenantTxn,
    project: ProjectId,
    release: &release::Model,
) -> Result<Looked, DbErr> {
    let product = profile::Entity::find_by_id(project.uuid())
        .one(txn.conn())
        .await?;
    let mut terms = vec![release.headline.clone()];
    let mut addresses = Vec::new();
    if let Some(product) = product {
        terms.push(product.name.clone());
        addresses = product_addresses(
            product.website_url.as_deref(),
            product.repository_url.as_deref(),
        );
    }
    terms.retain(|term| !term.trim().is_empty());
    Ok(Looked { terms, addresses })
}

async fn read(outbound: &dyn Outbound, url: &str, looked: &Looked) -> Read {
    let page = pages::page(outbound, url, url, &looked.terms, &looked.addresses).await;
    let link = page.link.flatten();
    let state = match page.state {
        PageState::Found if page.mentions => PickupState::Live,
        PageState::Found => PickupState::Missing,
        PageState::Gone => PickupState::Gone,
        PageState::Unreadable => PickupState::Unreadable,
    };
    Read {
        state,
        link_href: link.as_ref().map(|found| found.href.clone()),
        link_rel: link
            .map(|found| found.rel.join(" "))
            .filter(|words| !words.is_empty()),
        indexable: page.indexable,
    }
}

fn noted(row: pickup::Model, found: Read, at: OffsetDateTime) -> pickup::ActiveModel {
    let mut row = row.into_active_model();
    row.state = Set(found.state);
    row.link_href = Set(found.link_href);
    row.link_rel = Set(found.link_rel);
    row.indexable = Set(found.indexable);
    row.checked_at = Set(at);
    row
}

async fn answer(
    cx: &ModuleContext,
    caller: &Principal,
    txn: TenantTxn,
    project: ProjectId,
    release: Uuid,
) -> ApiResult<Json<DistributionView>> {
    let rows = pickups_of(&txn, release).await?;
    txn.commit().await?;
    let scope = TenantScope::of(caller);
    let call = cx.call(&caller.workspace);
    let pickups = ranked(cx, &scope, &call, project, rows).await?;
    let pickups = cited(cx, &scope, &call, project, pickups).await?;
    Ok(Json(DistributionView {
        outlets: outlets(cx),
        pickups,
    }))
}

/// Show where a press release goes
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/press-releases/{releaseId}/distribution",
    operation_id = "getPressDistribution",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("releaseId" = Uuid, Path, description = "The release."),
    ),
    responses((status = 200, description = "Successful response.", body = DistributionView))
)]
pub(crate) async fn get_press_distribution(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, release)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<DistributionView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let found = release_of(&txn, project, release).await?;
    answer(&cx, &caller, txn, project, found.id).await
}

/// Follow a page where a press release went live
///
/// Reads the page once. A release keeps at most 50 pages.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/press-releases/{releaseId}/pickups",
    operation_id = "addPressPickup",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("releaseId" = Uuid, Path, description = "The release."),
    ),
    request_body = PickupInput,
    responses((status = 200, description = "Successful response.", body = DistributionView))
)]
pub(crate) async fn add_press_pickup(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, release)): Path<(Uuid, Uuid)>,
    Body(input): Body<PickupInput>,
) -> ApiResult<Json<DistributionView>> {
    let url = trim(&input.url).to_owned();
    let Some(site) = site_host(&url) else {
        return Err(Problem::bad_request(NOT_A_PAGE).into());
    };
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let found = release_of(&txn, project, release).await?;
    let of_release = pickup::Column::ReleaseId.eq(found.id);
    let count = pickup::Entity::find()
        .filter(of_release.clone())
        .count(txn.conn())
        .await?;
    if count >= MOST_PICKUPS {
        return Err(conflict(TOO_MANY).into());
    }
    let same_page = pickup::Column::Url.eq(url.as_str());
    let taken = pickup::Entity::find()
        .filter(of_release)
        .filter(same_page)
        .one(txn.conn())
        .await?;
    if taken.is_some() {
        return Err(conflict(ONE_A_PAGE).into());
    }
    let looked = looked_for(&txn, project, &found).await?;
    // The page is read before the row is written, so a slow site holds no transaction open.
    txn.rollback().await?;
    let outbound = cx.outbound_for(&TenantScope::of(&caller));
    let read_now = read(&outbound, &url, &looked).await;
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let now = cx.now();
    let row = pickup::Model {
        id: cx.ids().next(),
        workspace_id: caller.workspace.id.uuid(),
        project_id: project.uuid(),
        release_id: found.id,
        site,
        url,
        state: PickupState::Unreadable,
        link_href: None,
        link_rel: None,
        indexable: None,
        checked_at: now,
        added_at: now,
    };
    noted(row, read_now, now).insert(txn.conn()).await?;
    answer(&cx, &caller, txn, project, found.id).await
}

/// Check the pages where a press release went live
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/press-releases/{releaseId}/pickups/check",
    operation_id = "checkPressPickups",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("releaseId" = Uuid, Path, description = "The release."),
    ),
    responses((status = 200, description = "Successful response.", body = DistributionView))
)]
pub(crate) async fn check_press_pickups(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, release)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<DistributionView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let found = release_of(&txn, project, release).await?;
    let looked = looked_for(&txn, project, &found).await?;
    let rows = pickups_of(&txn, found.id).await?;
    txn.rollback().await?;
    let outbound = cx.outbound_for(&TenantScope::of(&caller));
    let mut read_rows = Vec::with_capacity(rows.len());
    for row in rows {
        let read_now = read(&outbound, &row.url, &looked).await;
        read_rows.push((row.id, noted(row, read_now, cx.now())));
    }
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    for (page, row) in read_rows {
        // A page no longer followed stays so: the update finds no row and changes nothing.
        pickup::Entity::update_many()
            .set(row)
            .filter(pickup::Column::ReleaseId.eq(found.id))
            .filter(pickup::Column::Id.eq(page))
            .exec(txn.conn())
            .await?;
    }
    answer(&cx, &caller, txn, project, found.id).await
}

/// Stop following a page where a press release went live
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/press-releases/{releaseId}/pickups/{pickupId}",
    operation_id = "removePressPickup",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("releaseId" = Uuid, Path, description = "The release."),
        ("pickupId" = Uuid, Path, description = "The page."),
    ),
    responses((status = 200, description = "Successful response.", body = DistributionView))
)]
pub(crate) async fn remove_press_pickup(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, release, page)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Json<DistributionView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let found = release_of(&txn, project, release).await?;
    let removed = pickup::Entity::delete_many()
        .filter(pickup::Column::ReleaseId.eq(found.id))
        .filter(pickup::Column::Id.eq(page))
        .exec(txn.conn())
        .await?;
    if removed.rows_affected == 0 {
        return Err(Problem::not_found(NOT_HERE).into());
    }
    answer(&cx, &caller, txn, project, found.id).await
}
