// SPDX-License-Identifier: Apache-2.0
//! The terms that make a query a brand query.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{Opened, open};
use crate::domain::brand::{checked_terms, default_terms};
use crate::store::brand::{save_terms, saved_terms};

/// The brand terms of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SiteDataBrandTermsView {
    /// The terms in use, in lower case.
    pub(crate) terms: Vec<String>,
    /// True while the project saved none and the terms come from its name and domain.
    pub(crate) made_from_project: bool,
}

/// The brand terms an owner saves.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SiteDataBrandTermsInput {
    /// 2 to 60 characters each, at most 50. An empty list goes back to the terms made from the project.
    pub(crate) terms: Vec<String>,
}

/// The terms in use for a project, read in a transaction that is open: those saved, or those made from its name and
/// domain.
pub(crate) async fn terms_in(txn: &TenantTxn, opened: &Opened) -> Result<Vec<String>, DbErr> {
    let saved = saved_terms(txn, opened.id()).await?;
    if !saved.is_empty() {
        return Ok(saved);
    }
    let project = &opened.project;
    Ok(default_terms(&project.name, &project.domain))
}

/// The terms in use for a project: those saved, or those made from its name and domain.
pub(crate) async fn terms_of(
    cx: &ModuleContext,
    opened: &Opened,
) -> ApiResult<SiteDataBrandTermsView> {
    let txn = cx.txn(&opened.scope).await?;
    let saved = saved_terms(&txn, opened.id()).await?;
    txn.rollback().await?;
    if !saved.is_empty() {
        return Ok(SiteDataBrandTermsView {
            terms: saved,
            made_from_project: false,
        });
    }
    let project = &opened.project;
    Ok(SiteDataBrandTermsView {
        terms: default_terms(&project.name, &project.domain),
        made_from_project: true,
    })
}

/// Read the brand terms of a project
#[utoipa::path(
    get,
    path = "/v1/projects/{projectId}/site-data/brand-terms",
    operation_id = "getSiteDataBrandTerms",
    params(("projectId" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The terms in use.", body = SiteDataBrandTermsView))
)]
pub(crate) async fn get_site_data_brand_terms(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
) -> ApiResult<Json<SiteDataBrandTermsView>> {
    let opened = open(&cx, &caller, project).await?;
    Ok(Json(terms_of(&cx, &opened).await?))
}

/// Save the brand terms of a project
///
/// The terms replace those saved before. Each is kept in lower case with its accents; two terms that differ only in
/// their spaces are one.
#[utoipa::path(
    put,
    path = "/v1/projects/{projectId}/site-data/brand-terms",
    operation_id = "saveSiteDataBrandTerms",
    params(("projectId" = Uuid, Path, description = "The project.")),
    request_body = SiteDataBrandTermsInput,
    responses((status = 200, description = "The terms in use.", body = SiteDataBrandTermsView))
)]
pub(crate) async fn save_site_data_brand_terms(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(project): Path<Uuid>,
    Body(input): Body<SiteDataBrandTermsInput>,
) -> ApiResult<Json<SiteDataBrandTermsView>> {
    let terms = checked_terms(&input.terms)
        .map_err(|refused| Problem::new(422, "invalid_terms", refused.sentence()))?;
    let opened = open(&cx, &caller, project).await?;
    let txn = cx.txn(&opened.scope).await?;
    save_terms(&txn, cx.ids(), opened.id(), &terms, cx.now()).await?;
    txn.commit().await?;
    Ok(Json(terms_of(&cx, &opened).await?))
}

pub(crate) fn get_terms_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_site_data_brand_terms"))
        .no_outside_text()
        .description("Read the terms that make a search query a brand query for a project: those an owner saved, or those made from its name and domain.")
        .hints(ToolHints::reads())
}

pub(crate) fn save_terms_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("save_site_data_brand_terms"))
        .no_outside_text()
        .description("Replace the brand terms of a project. An empty list goes back to the terms made from its name and domain.")
        .hints(hints)
}
