// SPDX-License-Identifier: Apache-2.0
//! The brand of a project and its competitors.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_answer_text::keys::name_key;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::setup::chosen_model;
use super::{Opened, open};
use crate::domain::setup::{domains, names, website};
use crate::labelling::after_save;
use crate::reading::read_soon;
use crate::store::companies::{
    BrandWrite, CompanyRead, CompanyWrite, brand_of, chosen_judge, companies_of,
};
use crate::store::pauses::paused_since;
use crate::store::prompts::work_out_branded;
use crate::tables::kinds::{CompanyKind, DomainKind, JudgeMode};

/// A domain or an account of a company.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DomainView {
    /// A host such as `acme.example.com`, or a host with a path for an account.
    pub(crate) domain: String,
    /// `site` or `social`.
    #[serde(default = "site")]
    pub(crate) kind: String,
}

fn site() -> String {
    "site".to_owned()
}

/// A company as the screens show it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CompanyView {
    pub(crate) id: Uuid,
    /// `brand` or `competitor`.
    pub(crate) kind: String,
    pub(crate) name: String,
    pub(crate) other_names: Vec<String>,
    pub(crate) description: Option<String>,
    pub(crate) domains: Vec<DomainView>,
    /// The company this one was merged into.
    pub(crate) merged_into: Option<Uuid>,
}

impl From<CompanyRead> for CompanyView {
    fn from(read: CompanyRead) -> Self {
        let kind = match read.company.kind {
            CompanyKind::Brand => "brand",
            CompanyKind::Competitor => "competitor",
        };
        let domains = read.domains.into_iter().map(|(domain, kind)| DomainView {
            domain,
            kind: kind_name(kind).to_owned(),
        });
        let own = name_key(&read.company.name);
        let others = read.names.into_iter().filter(|name| name_key(name) != own);
        Self {
            id: read.company.id,
            kind: kind.to_owned(),
            other_names: others.collect(),
            name: read.company.name,
            description: read.company.description,
            domains: domains.collect(),
            merged_into: read.company.merged_into,
        }
    }
}

const fn kind_name(kind: DomainKind) -> &'static str {
    match kind {
        DomainKind::Site => "site",
        DomainKind::Social => "social",
    }
}

/// The brand of a project.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BrandView {
    /// The site as it was given: its host, and the path the brand is.
    pub(crate) website: String,
    /// `model` with tone and recommendations, or `names` by the names alone.
    pub(crate) judge_mode: String,
    /// The plugin of the model that reads the answers and labels the prompts. Until one is chosen, the answers are read
    /// for the names alone and the prompts have no labels.
    pub(crate) judge_plugin: Option<String>,
    /// The exact model of that plugin; its own choice when empty.
    pub(crate) judge_model: Option<String>,
    /// Goes up with every change of the brand. A save that names it is refused once the brand changed.
    pub(crate) revision: i64,
    pub(crate) paused: bool,
    pub(crate) company: CompanyView,
}

/// What a person saves of a company.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CompanyInput {
    /// Empty for a new competitor.
    #[serde(default)]
    pub(crate) id: Option<Uuid>,
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) other_names: Vec<String>,
    #[serde(default)]
    pub(crate) description: Option<String>,
    #[serde(default)]
    pub(crate) domains: Vec<DomainView>,
}

/// What a person saves of the brand.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct BrandInput {
    pub(crate) name: String,
    /// A domain such as `example.com`, or an address with a path such as `example.com/shoes`.
    pub(crate) website: String,
    #[serde(default)]
    pub(crate) other_names: Vec<String>,
    #[serde(default)]
    pub(crate) description: Option<String>,
    #[serde(default)]
    pub(crate) domains: Vec<DomainView>,
    /// `model` or `names`; `model` when empty.
    #[serde(default)]
    pub(crate) judge_mode: Option<String>,
    /// The plugin of the model that reads the answers and labels the prompts, such as `ever.model.fake`. Empty keeps
    /// the model that was chosen before.
    #[serde(default)]
    pub(crate) judge_plugin: Option<String>,
    /// The exact model of `judgePlugin`; the plugin's own choice when empty. Refused without a plugin.
    #[serde(default)]
    pub(crate) judge_model: Option<String>,
    /// The `revision` of the brand these fields were read from, or 0 when there was none. The save is refused when the
    /// brand changed since. Empty saves over whatever stands.
    #[serde(default)]
    pub(crate) revision: Option<i64>,
}

fn refused(code: &'static str, sentence: &'static str) -> Problem {
    Problem::new(422, code, sentence)
}

fn company_write(
    name: &str,
    other_names: &[String],
    description: Option<String>,
    written: &[DomainView],
) -> Result<CompanyWrite, Problem> {
    let names = names(name, other_names).map_err(|sentence| refused("invalid_names", sentence))?;
    let hosts: Vec<String> = written.iter().map(|one| one.domain.clone()).collect();
    let kept = domains(&hosts).map_err(|sentence| refused("invalid_domains", sentence))?;
    let mut domains = Vec::new();
    for domain in kept {
        let given = written
            .iter()
            .find(|one| super::same_domain(&one.domain, &domain));
        let kind = match given.map(|one| one.kind.as_str()) {
            Some("social") => DomainKind::Social,
            Some("site") | None => DomainKind::Site,
            Some(_) => {
                return Err(refused(
                    "invalid_domains",
                    "A domain is a site or a social account.",
                ));
            }
        };
        domains.push((domain, kind));
    }
    let description = description
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
    Ok(CompanyWrite {
        names,
        description,
        domains,
    })
}

fn brand_write(input: BrandInput) -> Result<BrandWrite, Problem> {
    let website =
        website(&input.website).map_err(|sentence| refused("invalid_website", sentence))?;
    let judge_mode = match input.judge_mode.as_deref() {
        None | Some("model") => JudgeMode::Model,
        Some("names") => JudgeMode::Names,
        Some(_) => {
            return Err(refused(
                "invalid_judge_mode",
                "Choose to judge by a model or by names alone.",
            ));
        }
    };
    let judge = match (input.judge_plugin.as_deref(), input.judge_model.as_deref()) {
        (Some(plugin), name) => Some(chosen_model(plugin, name)?),
        (None, Some(_)) => {
            let sentence = "Say which plugin the model belongs to.";
            return Err(refused("invalid_model", sentence));
        }
        (None, None) => None,
    };
    let company = company_write(
        &input.name,
        &input.other_names,
        input.description,
        &input.domains,
    )?;
    Ok(BrandWrite {
        website,
        judge_mode,
        judge,
        company,
        seen: input.revision,
    })
}

pub(crate) fn get_brand_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_visibility_brand"))
        .description(
            "Read the brand a project tracks in answer engines: its names, site and domains.",
        )
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn save_brand_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("save_visibility_brand"))
        .description("Set the brand of a project: its name, up to 50 other names, its site, its domains, and whether a model reads the answers and which one. Give the revision you read, so a change made meanwhile is not lost. After other names, domains or another way of reading, answers already stored are read again; with a model, that is up to one short call for each.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn list_companies_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_visibility_companies"))
        .description("List the competitors a project tracks in answer engines, with their names and domains.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn save_company_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("save_visibility_company"))
        .changes(super::shown::company_saved("Saves this company as it stands here."))
        .description("Add a competitor, or change one by its id. A renamed competitor keeps its id and its history.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn merge_companies_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(true).idempotent(false);
    ToolNote::new(ToolName::from_static("merge_visibility_companies"))
        .changes(super::shown::merged("Makes one company of these."))
        .description("Merge competitors that are one company into another tracked company. Their names, domains and history go to it, and nothing takes them apart again.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn remove_company_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(true).idempotent(true);
    ToolNote::new(ToolName::from_static("remove_visibility_company"))
        .changes(super::shown::company("Removes this company."))
        .no_outside_text()
        .description("Stop tracking a competitor. Its counts in past answers are removed with it.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .rename(Member::path("companyId"), "companyId")
}

/// Read the brand a project tracks
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/brand",
    operation_id = "getVisibilityBrand",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The brand with its names and domains.", body = BrandView))
)]
pub(crate) async fn get_visibility_brand(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<BrandView>> {
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let found = brand_of(&txn, project).await?;
    let (brand, company) = found.ok_or_else(no_brand)?;
    let paused = paused_since(&txn, project).await?.is_some();
    Ok(Json(BrandView {
        website: format!(
            "{}{}",
            brand.host,
            brand.scope_path.as_deref().unwrap_or_default()
        ),
        judge_mode: match brand.judge_mode {
            JudgeMode::Model => "model",
            JudgeMode::Names => "names",
        }
        .to_owned(),
        judge_plugin: brand.judge_plugin_id,
        judge_model: brand.judge_model,
        revision: brand.revision,
        paused,
        company: company.into(),
    }))
}

fn no_brand() -> Problem {
    Problem::new(
        404,
        "brand_not_set",
        "Set up the brand of this project first.",
    )
}

/// Set the brand of a project
///
/// A new name or domain, or another way of reading, queues every stored answer of the project to be read again, so past
/// counts change without a new sample. With a model, other names cost up to one short call for each answer that names
/// the company, another way of reading up to one for each answer that names any, and other domains none.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/visibility/brand",
    operation_id = "saveVisibilityBrand",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = BrandInput,
    responses(
        (status = 200, description = "The brand as saved.", body = BrandView),
        (status = 409, description = "The brand changed since the revision that was given.")
    )
)]
pub(crate) async fn save_visibility_brand(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<BrandInput>,
) -> ApiResult<Json<BrandView>> {
    let write = brand_write(input)?;
    let opened = open(&cx, &caller, id).await?;
    let saved = opened.writer(&cx).save_brand(write).await;
    let saved = saved.map_err(super::refusal)?;
    work_out_branded(&opened.txn, opened.project, cx.now()).await?;
    if chosen_judge(&saved).is_some() {
        // Prompts saved before a model was chosen still wait for their labels.
        let label = after_save(opened.project, cx.now());
        cx.jobs().add(&opened.txn, label).await?;
    }
    read_soon(&cx, &opened.txn, opened.project).await?;
    opened.txn.commit().await?;
    get_visibility_brand(State(cx), SignedIn(caller), Path(id)).await
}

/// List the competitors a project tracks
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/companies",
    operation_id = "listVisibilityCompanies",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The competitors, the first added first.", body = Vec<CompanyView>))
)]
pub(crate) async fn list_visibility_companies(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<CompanyView>>> {
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    let found = companies_of(&txn, project, CompanyKind::Competitor).await?;
    Ok(Json(found.into_iter().map(CompanyView::from).collect()))
}

/// Add or change a competitor
///
/// Without an id it adds one, with an id it changes that one; a project tracks at most 500.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/visibility/companies",
    operation_id = "saveVisibilityCompany",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = CompanyInput,
    responses((status = 200, description = "The competitor as saved.", body = CompanyView))
)]
pub(crate) async fn save_visibility_company(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<CompanyInput>,
) -> ApiResult<Json<CompanyView>> {
    let write = company_write(
        &input.name,
        &input.other_names,
        input.description,
        &input.domains,
    )?;
    let opened = open(&cx, &caller, id).await?;
    let saved = opened
        .writer(&cx)
        .save_competitor(input.id, write)
        .await
        .map_err(super::refusal)?;
    read_soon(&cx, &opened.txn, opened.project).await?;
    let found = companies_of(&opened.txn, opened.project, CompanyKind::Competitor).await?;
    let company = found.into_iter().find(|one| one.company.id == saved);
    let company =
        company.ok_or_else(|| Problem::new(500, "lost", "The competitor was not saved."))?;
    opened.txn.commit().await?;
    Ok(Json(company.into()))
}

/// Stop tracking a competitor
#[utoipa::path(
    delete,
    path = "/v1/projects/{id}/visibility/companies/{companyId}",
    operation_id = "removeVisibilityCompany",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("companyId" = Uuid, Path, description = "The competitor.")
    ),
    responses((status = 204, description = "It is no longer tracked."))
)]
pub(crate) async fn remove_visibility_company(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, company)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let opened = open(&cx, &caller, id).await?;
    opened
        .writer(&cx)
        .remove_competitor(company)
        .await
        .map_err(super::refusal)?;
    opened.txn.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Which competitors become one company.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct MergeInput {
    /// The company that stays: the brand or a competitor.
    pub(crate) into: Uuid,
    /// The competitors that become part of it.
    pub(crate) merged: Vec<Uuid>,
}

/// Merge competitors into another company
///
/// The merged competitors' names, domains, verdicts and claims go to the company that stays, and every stored answer is
/// read again, so its history counts both from then on. A merge cannot be undone.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/visibility/companies/merge",
    operation_id = "mergeVisibilityCompanies",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = MergeInput,
    responses((status = 200, description = "The company that stays, with every name and domain.", body = CompanyView))
)]
pub(crate) async fn merge_visibility_companies(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<MergeInput>,
) -> ApiResult<Json<CompanyView>> {
    let few = (1..=MOST_MERGED).contains(&input.merged.len());
    if !few {
        return Err(refused("invalid_merge", "Merge 1 to 50 competitors at once.").into());
    }
    let opened = open(&cx, &caller, id).await?;
    let writer = opened.writer(&cx);
    writer
        .merge(input.into, &input.merged)
        .await
        .map_err(super::refusal)?;
    read_soon(&cx, &opened.txn, opened.project).await?;
    let mut found = companies_of(&opened.txn, opened.project, CompanyKind::Competitor).await?;
    found.extend(companies_of(&opened.txn, opened.project, CompanyKind::Brand).await?);
    let company = found.into_iter().find(|one| one.company.id == input.into);
    let company = company.ok_or_else(|| Problem::new(500, "lost", "The company was not saved."))?;
    work_out_branded(&opened.txn, opened.project, cx.now()).await?;
    opened.txn.commit().await?;
    Ok(Json(company.into()))
}

/// The most competitors merged in one call.
const MOST_MERGED: usize = 50;
