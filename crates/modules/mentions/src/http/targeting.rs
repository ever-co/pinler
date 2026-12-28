// SPDX-License-Identifier: Apache-2.0
//! Which prospects a project wants, and the sites it never approaches.

use std::sync::LazyLock;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_host_rules::page::imported_address;
use ever_pinler_host_rules::site::blocked_by;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_text_rules::characters::trim;
use sea_orm::{ColumnTrait as _, Condition};
use serde::Deserialize;
use serde_json::json;
use utoipa::ToSchema;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::{Array, ArrayBuilder, ObjectBuilder, Type};
use uuid::Uuid;

use super::open;
use super::prospects::listed;
use super::questions::WIDER;
use super::views::{BlockedView, BlockingView, TargetingView};
use crate::prospects as store;
use crate::settings;
use crate::tables::prospect;

/// The most sites a project blocks.
const MOST_BLOCKED: usize = 500;

const CHANGED_SINCE_OPENED: &str =
    "The targeting changed since you opened it. Open it again, then save.";
const WRONG_LANGUAGE: &str =
    "Give each language as its two or three letter code, such as en or fr.";
const TOO_MANY_LANGUAGES: &str = "Keep at most 20 languages.";
const WRONG_SITE: &str = "Give each domain as its site, such as example.com.";
const NO_SITES: &str = "Give at least one domain.";
const TOO_MANY_SITES: &str = "Block at most 500 domains.";
const FULL: &str = "Block at most 500 domains. Unblock some first.";
const ANY_CODE: &str = "The operation answers a code of another shape with the old sentence, so the tool no longer refuses one first.";

pub(crate) fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_outreach_targeting"))
        .description("Read the outreach targeting: the reasons left out, the languages kept (none means every language) and the blocked domains, with the revision to send when saving.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn save_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(true).idempotent(true);
    ToolNote::new(ToolName::from_static("save_outreach_targeting"))
        .description("Save the reasons to leave out and the language codes to keep, such as en or fr. Send the revision get_outreach_targeting returned. The next refresh skips open prospects found only for reasons left out.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .differs("revision", WIDER)
        .differs("languages", ANY_CODE)
}

pub(crate) fn blocked_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_blocked_domains"))
        .description("List the sites never to approach. A blocked site covers its subdomains.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn block_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(true).idempotent(true);
    ToolNote::new(ToolName::from_static("block_domains"))
        .description("Block sites never to approach, such as example.com. Their open and shortlisted prospects are skipped, and refresh and import leave them out from then on.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn unblock_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("unblock_domains"))
        .description("Remove sites from the blocked list. Prospects skipped when they were blocked stay skipped. A program with a key is always refused: the person then unblocks the site in Pinler.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .a_person_decides(
            Decision::new("Takes these sites off the list of sites never to approach. Refresh and import can find them again.")
                .shows("Sites", "input.domains[]"),
        )
}

/// A kind of reason the targeting can leave out. "Leaves you out" is not among them: it follows the reading of a page
/// found for another reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = TargetingReason)]
pub(crate) enum TargetingReason {
    Cited,
    LinkGap,
    RankingList,
    Imported,
}

impl TargetingReason {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Cited => "cited",
            Self::LinkGap => "link-gap",
            Self::RankingList => "ranking-list",
            Self::Imported => "imported",
        }
    }
}

/// The targeting as it should be kept.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = OutreachTargetingInput)]
pub(crate) struct TargetingInput {
    /// The revision that was read.
    #[schema(minimum = 0)]
    revision: i32,
    /// Reasons to leave out. Leaves you out is not among them: it follows the reading of a page found for another reason.
    #[schema(inline)]
    skip_reasons: Vec<TargetingReason>,
    #[schema(schema_with = languages_asked)]
    languages: Vec<String>,
}

fn languages_asked() -> Array {
    let code = ObjectBuilder::new()
        .schema_type(Type::String)
        .min_length(Some(2))
        .max_length(Some(3));
    let said = Extensions::from_iter([("x-too-many", json!(TOO_MANY_LANGUAGES))]);
    ArrayBuilder::new()
        .items(code)
        .max_items(Some(20))
        .extensions(Some(said))
        .build()
}

/// Sites, each with the sites below it.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = BlockDomainsInput)]
pub(crate) struct SitesInput {
    #[schema(schema_with = sites_asked)]
    domains: Vec<String>,
}

fn sites_asked() -> Array {
    listed(MOST_BLOCKED, 253, NO_SITES, TOO_MANY_SITES)
}

static LANGUAGE: LazyLock<Option<regex::Regex>> =
    LazyLock::new(|| regex::Regex::new("^[a-z]{2,3}$").ok());

/// The texts of a list, each once and in their order.
fn once(texts: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for text in texts {
        if !kept.contains(&text) {
            kept.push(text);
        }
    }
    kept
}

/// The hosts of these sites, or the sentence for a text that names none.
fn hosts(domains: &[String]) -> Result<Vec<String>, Problem> {
    let hosts = domains.iter().map(|domain| {
        let site = imported_address(domain).map(|site| site.host);
        site.ok_or_else(|| Problem::bad_request(WRONG_SITE))
    });
    hosts.collect()
}

/// Read the outreach targeting
///
/// Reasons left out, languages kept and blocked domains. Revision 0 means nothing was saved yet.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/outreach/targeting",
    operation_id = "getOutreachTargeting",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = TargetingView))
)]
pub(crate) async fn get_outreach_targeting(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<TargetingView>> {
    let opened = open(&cx, &caller, id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let row = settings::find(&txn, opened.id).await?;
    txn.rollback().await?;
    Ok(Json(TargetingView::of(row)))
}

/// Save the outreach targeting
///
/// Saves the reasons to leave out and the languages to keep. The revision sent must be the current one. The next refresh
/// skips open prospects found only for reasons left out.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/outreach/targeting",
    operation_id = "saveOutreachTargeting",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = TargetingInput,
    responses((status = 200, description = "Successful response.", body = TargetingView))
)]
pub(crate) async fn save_outreach_targeting(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<TargetingInput>,
) -> ApiResult<Json<TargetingView>> {
    let opened = open(&cx, &caller, id).await?;
    let languages = input.languages.iter();
    let languages = once(languages.map(|language| trim(language).to_lowercase()));
    let is_code = |language: &String| {
        let code = LANGUAGE.as_ref();
        code.is_some_and(|code| code.is_match(language))
    };
    if !languages.iter().all(is_code) {
        return Err(Problem::bad_request(WRONG_LANGUAGE).into());
    }
    let reasons = input.skip_reasons.iter();
    let reasons = once(reasons.map(|reason| reason.as_str().to_owned()));
    let txn = cx.txn(&opened.scope).await?;
    let held = settings::hold(&txn, opened.id, cx.now()).await?;
    let saved = settings::save_targeting(&txn, held, input.revision, reasons, languages, cx.now());
    let Some(saved) = saved.await? else {
        let changed = Problem::conflict("targeting_conflict", CHANGED_SINCE_OPENED);
        return Err(changed.into());
    };
    txn.commit().await?;
    Ok(Json(TargetingView::of(Some(saved))))
}

/// List blocked domains
///
/// Sites never to approach, their subdomains included.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/outreach/blocked-domains",
    operation_id = "listBlockedDomains",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = BlockedView))
)]
pub(crate) async fn list_blocked_domains(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<BlockedView>> {
    let opened = open(&cx, &caller, id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let row = settings::find(&txn, opened.id).await?;
    txn.rollback().await?;
    let domains = row.map_or_default(|row| row.blocked_sites);
    Ok(Json(BlockedView { domains }))
}

/// Block domains
///
/// Adds sites never to approach. Their open and shortlisted prospects are skipped with the reason, and refresh and import
/// leave them out from then on.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/outreach/blocked-domains",
    operation_id = "blockDomains",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = SitesInput,
    responses((status = 200, description = "Successful response.", body = BlockingView))
)]
pub(crate) async fn block_domains(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<SitesInput>,
) -> ApiResult<Json<BlockingView>> {
    let opened = open(&cx, &caller, id).await?;
    let hosts = hosts(&input.domains)?;
    let txn = cx.txn(&opened.scope).await?;
    let held = settings::hold(&txn, opened.id, cx.now()).await?;
    let sites = once(held.blocked_sites.iter().chain(&hosts).cloned());
    if sites.len() > MOST_BLOCKED {
        return Err(Problem::bad_request(FULL).into());
    }
    let saved = settings::save_blocked(&txn, &held, sites, cx.now()).await?;
    let wanted = store::not_skipped(&txn, opened.id, None).await?;
    let mut skipped = 0;
    for host in once(hosts.iter().cloned()) {
        // Each prospect names the first of the new sites that covers it, as it did when they were skipped one by one.
        let covered = wanted
            .iter()
            .filter(|row| blocked_by(&row.host, &hosts) == Some(host.as_str()));
        let ids: Vec<Uuid> = covered.map(|row| row.id).collect();
        if ids.is_empty() {
            continue;
        }
        let these = Condition::all().add(prospect::Column::Id.is_in(ids));
        let reason = format!("Blocked: {host}.");
        let done = store::skip(&cx, &txn, opened.id, these, &reason).await?;
        skipped += done.len();
    }
    txn.commit().await?;
    Ok(Json(BlockingView {
        domains: saved.blocked_sites,
        skipped,
    }))
}

/// Unblock domains
///
/// Removes the sites from the blocked list. Prospects skipped when they were blocked stay skipped.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/outreach/blocked-domains/unblock",
    operation_id = "unblockDomains",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = SitesInput,
    responses((status = 200, description = "Successful response.", body = BlockedView))
)]
pub(crate) async fn unblock_domains(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<SitesInput>,
) -> ApiResult<Json<BlockedView>> {
    let opened = open(&cx, &caller, id).await?;
    let hosts = hosts(&input.domains)?;
    let txn = cx.txn(&opened.scope).await?;
    let held = settings::hold(&txn, opened.id, cx.now()).await?;
    let mut kept = held.blocked_sites.clone();
    kept.retain(|site| !hosts.contains(site));
    if kept == held.blocked_sites {
        txn.rollback().await?;
        return Ok(Json(BlockedView { domains: kept }));
    }
    let saved = settings::save_blocked(&txn, &held, kept, cx.now()).await?;
    txn.commit().await?;
    Ok(Json(BlockedView {
        domains: saved.blocked_sites,
    }))
}
