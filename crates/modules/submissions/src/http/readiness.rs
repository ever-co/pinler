// SPDX-License-Identifier: Apache-2.0
//! Whether the product's own site is ready for its first submission, read from its home page.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_projects_api::{ProjectId, Projects};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::profiles;
use crate::read::pages;
use crate::readiness::{self, Check, Found, Key};

pub(crate) fn readiness_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_submission_readiness"))
        .description("Check whether the product's own site is ready before the first submission: whether its home page answers on https and links to a pricing page (needed when the product is paid or freemium), a privacy policy, terms and a contact page or email address, and whether it names an icon and a picture for link previews. Only the home page is read: a linked page counts without being opened. Tell the person what is missing before preparing entries.")
        .hints(ToolHints::reads().open_world(true))
        .rename(Member::path("id"), "projectId")
}

/// One check of the site.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ReadinessCheck)]
pub(crate) struct ReadinessCheckView {
    key: Key,
    state: Found,
    /// Whether the site counts as ready without it.
    needed: bool,
    /// The page or picture the home page links to. Null when none was found.
    #[schema(required = true)]
    url: Option<String>,
}

impl ReadinessCheckView {
    fn of(check: Check) -> Self {
        Self {
            key: check.key,
            state: check.found,
            needed: check.needed,
            url: check.url,
        }
    }
}

/// Whether the product's site is ready for its first submission.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SubmissionReadiness)]
pub(crate) struct SubmissionReadinessView {
    /// The address read: the website of the profile, else the project domain. Null when neither is set.
    #[schema(required = true)]
    site: Option<String>,
    /// Every needed check is met.
    ready: bool,
    /// The checks, in the order to show them.
    checks: Vec<ReadinessCheckView>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    read_at: OffsetDateTime,
}

/// Check the product site before submitting
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/submissions/readiness",
    operation_id = "getSubmissionReadiness",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = SubmissionReadinessView))
)]
pub(crate) async fn get_submission_readiness(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SubmissionReadinessView>> {
    let scope = TenantScope::of(&caller);
    let call = cx.call(&caller.workspace);
    let project = ProjectId::from(id);
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let found = projects.find(&call, project).await??;
    let txn = cx.txn(&scope).await?;
    let profile = profiles::find(&txn, project).await?;
    txn.rollback().await?;
    let website = profile
        .as_ref()
        .and_then(|profile| profile.website_url.as_deref());
    let pricing = profile.as_ref().map(|profile| profile.pricing);
    let site = readiness::address(website, &found.domain);
    let read = match site.as_deref().and_then(readiness::readable) {
        Some(address) => Some(pages::document(&cx.outbound_for(&scope), &address, &address).await),
        None => None,
    };
    let checks = readiness::checks(site.as_deref(), read.as_ref(), pricing);
    let ready = readiness::ready(&checks);
    Ok(Json(SubmissionReadinessView {
        site,
        ready,
        checks: checks.into_iter().map(ReadinessCheckView::of).collect(),
        read_at: cx.now(),
    }))
}
