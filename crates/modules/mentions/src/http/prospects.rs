// SPDX-License-Identifier: Apache-2.0
//! The prospects of a project: found in what it already holds, imported, read from their own site, shortlisted and
//! skipped.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_host_rules::page::imported_address;
use ever_pinler_http::{ApiResult, Body, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_data_api::{
    CitedPagesAsked, CompletedRunsAsked, LARGEST_CITED_PAGE_LIST, LONGEST_CITED_PAGE_DAYS,
    MAX_RUNS, PageOwner, ResearchData, RunOrder,
};
use ever_pinler_visibility_api::{CitingPagesAsked, Visibility};
use sea_orm::{ColumnTrait as _, Condition};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer};
use serde_json::json;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::{Array, ArrayBuilder, Object, ObjectBuilder, Type};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::cited_pages::checks;
use super::views::{
    ProspectImportView, ProspectRefreshView, ProspectView, ProspectsView, RefusedLineView,
};
use super::{Opened, open};
use crate::domain::product::Product;
use crate::domain::prospects::{
    Candidate, ExcludedSites, LINK_GAP, RANK, beside_candidate, cited_candidate, gather, imported,
    page_language, page_title, refused_move, run_candidates, shortlist_problem, site_refusal,
};
use crate::domain::reading::{PageFindings, page_findings};
use crate::domain::reasons::{Reading, ReasonKind, left_out_by_targeting};
use crate::neighbours::{optional, profile};
use crate::prospects::{self as store, Which};
use crate::questions::competitors;
use crate::tables::kinds::{PageState, ProspectState};
use crate::tables::{page_check, prospect, settings as settings_table};
use crate::{page_reader, settings};

const NO_PROSPECT: &str = "This prospect is not in this project.";
const WRONG_HOST: &str = "Give host as a site, such as example.com.";
const NO_REASON: &str = "Say in a few words why you skip it, such as \"Not about salons\".";
const REASON_LENGTH: &str = "Keep the reason between 1 and 300 characters.";
const NOTE_LENGTH: &str = "Keep the note under 300 characters.";
const NO_LINES: &str = "Paste at least one address.";
const TOO_MANY_LINES: &str = "Import at most 200 addresses at a time.";
const UNTARGETED: &str = "Left out by your targeting.";
/// Why a list tool names the defaults of its pages.
pub(super) const PAGES: &str = "The defaults of the pages stand in the schema now; without them an agent gets the first page as before.";
const ANY_SITE: &str = "The operation answers a text that names no site with the old sentence, so the tool no longer refuses one first.";

fn conflict(sentence: impl Into<String>) -> Problem {
    Problem::conflict("prospect_conflict", sentence)
}

pub(super) fn no_prospect() -> Problem {
    Problem::not_found(NO_PROSPECT)
}

pub(crate) fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_prospects"))
        .description("List mention prospects: pages and sites worth asking to mention the product, the ones found for the most reasons first. Each one carries why it was found (cited by answers, names competitors but not the product, links to a competitor and not to the product, ranks as a list, imported), its latest reading and its state. Counts give how many are open, shortlisted and skipped.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
        .differs("host", ANY_SITE)
        .differs("limit", PAGES)
        .differs("offset", PAGES)
}

pub(crate) fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_prospect"))
        .description(
            "Read one mention prospect with every reason it was found for and its latest reading.",
        )
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn refresh_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("refresh_prospects"))
        .no_outside_text()
        .description("Find mention prospects in what the project already holds, at no cost: other sites' pages its answers cited, the referring sites of its link gap runs and the ranked lists of its search result runs. The project's own sites, saved competitors and blocked domains are left out, and prospects already shortlisted or skipped keep their state.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
}

pub(crate) fn import_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("import_prospects"))
        .description("Add up to 200 page addresses or bare sites such as example.com, which stand for the whole site, with an optional note on where they came from. Lines that are not web addresses, blocked sites, the project's own sites and saved competitors come back refused with the reason.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn check_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("check_prospect"))
        .changes(super::shown::prospect("Reads this page again."))
        .description("Read a prospect's address from its own site and keep whether it is live, its language, and whether it links or names the product and the saved competitors. Read it before shortlisting: a reading older than 30 days does not count.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
}

pub(crate) fn update_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("update_prospect"))
        .changes(super::shown::prospect("Changes what happens with this page."))
        .description("Shortlist, skip or reopen a prospect. Shortlisting needs a reading from the last 30 days that found the page live, in a targeted language, without a link to the product, and only one address per site can be shortlisted. Skipping needs a short reason the person gave or agreed to.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// Which prospects.
#[derive(Debug, Clone, Deserialize, IntoParams)]
pub(crate) struct Asked {
    #[param(schema_with = state_asked, required = false)]
    state: Option<ProspectState>,
    #[param(schema_with = reason_asked, required = false)]
    reason: Option<ReasonKind>,
    /// Only the prospects on this site.
    #[serde(default, deserialize_with = "site_asked")]
    #[param(required = false, nullable = false)]
    host: Option<String>,
}

/// The site a list is asked for. A text that names none is refused here, before the page of the list is read.
fn site_asked<'de, D: Deserializer<'de>>(asked: D) -> Result<Option<String>, D::Error> {
    let asked = Option::<String>::deserialize(asked)?;
    let site = |host: String| imported_address(&host).map(|site| site.host);
    let named = asked.map(|host| site(host).ok_or_else(|| D::Error::custom(WRONG_HOST)));
    named.transpose()
}

/// One word of a list, with the sentence for every other one.
fn one_of(words: &[&str], said: &str) -> Object {
    ObjectBuilder::new()
        .schema_type(Type::String)
        .enum_values(Some(words.iter().copied()))
        .extensions(Some(Extensions::from_iter([("x-message", said)])))
        .build()
}

fn state_asked() -> Object {
    one_of(
        &["open", "shortlisted", "skipped"],
        "Give state as open, shortlisted or skipped.",
    )
}

fn reason_asked() -> Object {
    one_of(
        &ReasonKind::ALL.map(ReasonKind::as_str),
        "Give reason as cited, leaves-you-out, link-gap, ranking-list, imported.",
    )
}

/// Where a prospect goes.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = ProspectUpdateInput)]
pub(crate) struct UpdateInput {
    #[schema(inline)]
    state: ProspectState,
    /// Required to skip.
    #[schema(nullable = false, min_length = 1, max_length = 300, extensions(("x-trim" = json!(true)), ("x-message" = json!(REASON_LENGTH))))]
    skip_reason: Option<String>,
}

/// Pasted addresses.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = ProspectImportInput)]
pub(crate) struct ImportInput {
    #[schema(schema_with = lines_asked)]
    addresses: Vec<String>,
    /// Kept with the reason, such as where the list came from.
    #[schema(nullable = false, max_length = 300, extensions(("x-message" = json!(NOTE_LENGTH))))]
    note: Option<String>,
}

/// A list of texts with the sentences for one that is empty or too long.
pub(super) fn listed(most: usize, longest: usize, too_few: &str, too_many: &str) -> Array {
    let text = ObjectBuilder::new()
        .schema_type(Type::String)
        .min_length(Some(1))
        .max_length(Some(longest));
    let said = Extensions::from_iter([
        ("x-too-few", json!(too_few)),
        ("x-too-many", json!(too_many)),
    ]);
    ArrayBuilder::new()
        .items(text)
        .min_items(Some(1))
        .max_items(Some(most))
        .extensions(Some(said))
        .build()
}

fn lines_asked() -> Array {
    listed(200, 2048, NO_LINES, TOO_MANY_LINES)
}

/// The project's own sites and its saved competitors: nobody pitches them for a mention.
async fn excluded(cx: &ModuleContext, opened: &Opened) -> ApiResult<ExcludedSites> {
    let profile = profile(cx, &opened.scope, &opened.call, opened.id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let competitors = competitors(&txn, opened.id).await?;
    txn.rollback().await?;
    let own = Product::of(&opened.project, profile.as_ref()).terms().hosts;
    Ok(ExcludedSites { own, competitors })
}

/// List mention prospects
///
/// Pages and sites worth asking for a mention, the ones found for the most reasons first. Counts give how many prospects
/// are open, shortlisted and skipped, whatever the filters.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/prospects",
    operation_id = "listProspects",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project."), Asked, Paging),
    responses((status = 200, description = "Successful response.", body = ProspectsView))
)]
pub(crate) async fn list_prospects(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(asked): Query<Asked>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<ProspectsView>> {
    let opened = open(&cx, &caller, id).await?;
    let which = Which {
        state: asked.state,
        reason: asked.reason,
        host: asked.host,
    };
    let (limit, offset) = (paging.limit(), paging.offset());
    let txn = cx.txn(&opened.scope).await?;
    let (rows, total) = store::list(&txn, opened.id, &which, limit, offset).await?;
    let counts = store::counts(&txn, opened.id).await?;
    txn.rollback().await?;
    Ok(Json(ProspectsView {
        total,
        limit,
        offset,
        counts: counts.into(),
        prospects: rows.into_iter().map(ProspectView::from).collect(),
    }))
}

/// Read a mention prospect
///
/// One prospect with every reason it was found for and its latest reading.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/prospects/{prospectId}",
    operation_id = "getProspect",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("prospectId" = Uuid, Path, description = "The prospect.")
    ),
    responses((status = 200, description = "Successful response.", body = ProspectView))
)]
pub(crate) async fn get_prospect(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, prospect_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<ProspectView>> {
    let opened = open(&cx, &caller, id).await?;
    Ok(Json(found(&cx, &opened, prospect_id).await?.into()))
}

pub(super) async fn found(
    cx: &ModuleContext,
    opened: &Opened,
    id: Uuid,
) -> ApiResult<prospect::Model> {
    let txn = cx.txn(&opened.scope).await?;
    let row = store::find(&txn, opened.id, id).await?;
    txn.rollback().await?;
    Ok(row.ok_or_else(no_prospect)?)
}

/// The pages of other sites that answers cited in the last year, each with the reading the project has of it.
async fn cited(
    cx: &ModuleContext,
    opened: &Opened,
    research: &dyn ResearchData,
    competitor_sites: Vec<String>,
) -> ApiResult<Vec<Candidate>> {
    let asked = CitedPagesAsked {
        project: opened.id,
        days: LONGEST_CITED_PAGE_DAYS,
        owner: Some(PageOwner::Other),
        competitor_sites,
        limit: LARGEST_CITED_PAGE_LIST,
        offset: 0,
        page_id: None,
    };
    let found = research.cited_pages(&opened.call, asked).await??;
    let txn = cx.txn(&opened.scope).await?;
    let ids = found.pages.iter().map(|page| page.page_id.clone());
    let mut readings = checks(&txn, opened.id, ids).await?;
    txn.rollback().await?;
    let candidates = found.pages.iter().filter_map(|page| {
        let reading = readings.remove(&page.page_id).map(reading_of);
        cited_candidate(page, reading)
    });
    Ok(candidates.collect())
}

/// The pages that answers of the last year cite while they name a competitor and not the product; none where the
/// workspace does not follow its visibility.
async fn beside(cx: &ModuleContext, opened: &Opened) -> ApiResult<Vec<Candidate>> {
    let Some(visibility) = optional::<dyn Visibility>(cx, &opened.scope).await? else {
        return Ok(Vec::new());
    };
    let asked = CitingPagesAsked {
        project: opened.id,
        competitor: None,
        days: LONGEST_CITED_PAGE_DAYS,
    };
    let pages = visibility.citing_pages(&opened.call, asked).await??;
    Ok(pages.iter().filter_map(beside_candidate).collect())
}

/// The reading of a cited page as one of a prospect, to the millisecond a reading is kept with.
fn reading_of(check: page_check::Model) -> Reading {
    let milliseconds = check.checked_at.millisecond();
    let checked_at = check.checked_at.replace_millisecond(milliseconds);
    Reading {
        state: check.state,
        links_product: check.links_product,
        mentions_product: check.mentions_product,
        competitors_linked: check.competitors_linked,
        competitors_mentioned: check.competitors_mentioned,
        language: None,
        checked_at: checked_at.unwrap_or(check.checked_at),
    }
}

/// What the completed runs of the project found, the newest run first. Each kind of run has a limit of its own, so many
/// recent searches never hide the runs that compare links.
async fn researched(opened: &Opened, research: &dyn ResearchData) -> ApiResult<Vec<Candidate>> {
    let mut candidates = Vec::new();
    for capability in [LINK_GAP, RANK] {
        let asked = CompletedRunsAsked {
            project: opened.id,
            capabilities: vec![capability.to_owned()],
            order: RunOrder::Creation,
            limit: MAX_RUNS,
        };
        let runs = research.completed_runs(&opened.call, asked).await??;
        candidates.extend(runs.iter().flat_map(run_candidates));
    }
    Ok(candidates)
}

/// Skips the open prospects found only for reasons the targeting leaves out now.
async fn leave_out(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: ProjectId,
    left_out: &[ReasonKind],
) -> Result<usize, DbErr> {
    if left_out.is_empty() {
        return Ok(0);
    }
    let open = store::not_skipped(txn, project, Some(ProspectState::Open)).await?;
    let untargeted = open.into_iter();
    let untargeted = untargeted.filter(|row| left_out_by_targeting(&row.reasons.0, left_out));
    let ids: Vec<Uuid> = untargeted.map(|row| row.id).collect();
    if ids.is_empty() {
        return Ok(0);
    }
    let still_open = Condition::all()
        .add(prospect::Column::Id.is_in(ids))
        .add(prospect::Column::State.eq(ProspectState::Open));
    let skipped = store::skip(cx, txn, project, still_open, UNTARGETED).await?;
    Ok(skipped.len())
}

/// Find mention prospects
///
/// Gathers prospects from what the project already holds, at no cost: other sites' pages its answers cited in the last
/// year, those cited beside a competitor with the question and the passage, the referring sites of its link gap runs, and the ranked lists, comparisons and alternatives pages of its search
/// result runs. The project's own sites, saved competitors and blocked domains are left out. Prospects already shortlisted
/// or skipped keep their state. Without the research module, which holds all of this, nothing is searched.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/prospects/refresh",
    operation_id = "refreshProspects",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = ProspectRefreshView))
)]
pub(crate) async fn refresh_prospects(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ProspectRefreshView>> {
    let opened = open(&cx, &caller, id).await?;
    let research = cx.service::<dyn ResearchData>(&opened.scope).await?;
    let research = research.as_ref();
    let excluded = excluded(&cx, &opened).await?;
    // A page keeps the first reason for being cited, and the one of the visibility module says which question and what of.
    let mut found = beside(&cx, &opened).await?;
    found.extend(cited(&cx, &opened, research, excluded.competitors.clone()).await?);
    found.extend(researched(&opened, research).await?);
    let txn = cx.txn(&opened.scope).await?;
    let held = settings::hold(&txn, opened.id, cx.now()).await?;
    let left_out = settings::left_out(&held.skip_reasons);
    let candidates = gather(found, &left_out, &held.blocked_sites, &excluded);
    let stored = store::store(&cx, &txn, opened.id, candidates).await?;
    let left_out = leave_out(&cx, &txn, opened.id, &left_out).await?;
    txn.commit().await?;
    Ok(Json(ProspectRefreshView {
        added: stored.added,
        updated: stored.updated,
        left_out,
    }))
}

/// Import mention prospects
///
/// Adds pasted page addresses or bare sites, such as example.com, which stand for the whole site. Lines that are not web
/// addresses, blocked sites, the project's own sites and saved competitors are refused with the reason.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/prospects/import",
    operation_id = "importProspects",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = ImportInput,
    responses((status = 200, description = "Successful response.", body = ProspectImportView))
)]
pub(crate) async fn import_prospects(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<ImportInput>,
) -> ApiResult<Json<ProspectImportView>> {
    let opened = open(&cx, &caller, id).await?;
    let excluded = excluded(&cx, &opened).await?;
    let txn = cx.txn(&opened.scope).await?;
    let held = settings::hold(&txn, opened.id, cx.now()).await?;
    let note = input.note.as_deref();
    let (candidates, refused) = imported(input.addresses, note, &held.blocked_sites, &excluded);
    let stored = store::store(&cx, &txn, opened.id, candidates).await?;
    txn.commit().await?;
    Ok(Json(ProspectImportView {
        added: stored.added,
        updated: stored.updated,
        refused: refused.into_iter().map(RefusedLineView::from).collect(),
    }))
}

/// Read a mention prospect
///
/// Reads the address from its own site, following redirects on that site only, and keeps whether it is live, its language,
/// and whether it links or names the product and the saved competitors. Only https addresses are read.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/prospects/{prospectId}/check",
    operation_id = "checkProspect",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("prospectId" = Uuid, Path, description = "The prospect.")
    ),
    responses((status = 200, description = "Successful response.", body = ProspectView))
)]
pub(crate) async fn check_prospect(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, prospect_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<ProspectView>> {
    let opened = open(&cx, &caller, id).await?;
    let row = found(&cx, &opened, prospect_id).await?;
    let profile = profile(&cx, &opened.scope, &opened.call, opened.id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let competitors = competitors(&txn, opened.id).await?;
    txn.rollback().await?;
    let read = page_reader::read(&cx.outbound_for(&opened.scope), &row.address).await;
    let mut findings = PageFindings::default();
    let mut language = None;
    let mut title = None;
    if read.state == PageState::Found {
        let terms = Product::of(&opened.project, profile.as_ref()).terms();
        findings = page_findings(&read.source, &read.url, &terms, &competitors);
        language = page_language(&read.source);
        title = page_title(&read.source);
    }
    let reading = Reading {
        state: read.state,
        links_product: findings.links_product,
        mentions_product: findings.mentions_product,
        competitors_linked: findings.competitors_linked,
        competitors_mentioned: findings.competitors_mentioned,
        language,
        checked_at: cx.now(),
    };
    let txn = cx.txn(&opened.scope).await?;
    let kept = store::keep_reading(&cx, &txn, opened.id, row.id, reading, title).await?;
    let kept = kept.ok_or_else(no_prospect)?;
    txn.commit().await?;
    Ok(Json(kept.into()))
}

/// Shortlist or skip a mention prospect
///
/// Shortlisting needs a reading from the last 30 days that found the page live, in a targeted language, without a link to
/// the product, and one shortlisted address per site. When the targeting names languages, a page that declares none cannot
/// be shortlisted. A prospect on a blocked site, the project's own site or a saved competitor's site is neither shortlisted
/// nor reopened. Skipping needs a reason. Open puts the prospect back.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/prospects/{prospectId}",
    operation_id = "updateProspect",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("prospectId" = Uuid, Path, description = "The prospect.")
    ),
    request_body = UpdateInput,
    responses((status = 200, description = "Successful response.", body = ProspectView))
)]
pub(crate) async fn update_prospect(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, prospect_id)): Path<(Uuid, Uuid)>,
    Body(input): Body<UpdateInput>,
) -> ApiResult<Json<ProspectView>> {
    let opened = open(&cx, &caller, id).await?;
    let row = found(&cx, &opened, prospect_id).await?;
    if input.state == ProspectState::Skipped {
        let reason = input.skip_reason.filter(|reason| !reason.is_empty());
        let reason = reason.ok_or_else(|| Problem::bad_request(NO_REASON))?;
        let txn = cx.txn(&opened.scope).await?;
        let this = Condition::all().add(prospect::Column::Id.eq(row.id));
        let skipped = store::skip(&cx, &txn, opened.id, this, &reason).await?;
        let skipped = skipped.into_iter().next().ok_or_else(no_prospect)?;
        txn.commit().await?;
        return Ok(Json(skipped.into()));
    }
    let excluded = excluded(&cx, &opened).await?;
    let txn = cx.txn(&opened.scope).await?;
    let held = settings::hold(&txn, opened.id, cx.now()).await?;
    let row = store::hold(&txn, opened.id, row.id).await?;
    let row = row.ok_or_else(no_prospect)?;
    if let Some(refusal) = site_refusal(&row.host, &held.blocked_sites, &excluded) {
        return Err(conflict(refused_move(&refusal, row.state)).into());
    }
    if input.state == ProspectState::Shortlisted {
        may_be_shortlisted(&cx, &txn, &held, &row).await?;
    }
    let put = store::put(&cx, &txn, row.id, input.state).await?;
    txn.commit().await?;
    Ok(Json(put.into()))
}

/// One shortlisted address per site, so a site gets one pitch, and only a page a recent reading speaks for.
async fn may_be_shortlisted(
    cx: &ModuleContext,
    txn: &TenantTxn,
    held: &settings_table::Model,
    row: &prospect::Model,
) -> ApiResult<()> {
    let reading = row.reading.as_ref().map(|reading| &reading.0);
    if let Some(problem) = shortlist_problem(reading, &held.languages, cx.now()) {
        return Err(conflict(problem).into());
    }
    let Some(other) = store::shortlisted_beside(txn, row).await? else {
        return Ok(());
    };
    let host = &row.host;
    let sentence = format!(
        "Another address of {host} is already shortlisted: {other}. Keep one per site, so the site gets one pitch."
    );
    Err(conflict(sentence).into())
}
