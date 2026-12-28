// SPDX-License-Identifier: Apache-2.0
//! Where the articles of a project live on its site.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiError, ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use uuid::Uuid;

use super::{Opened, open};
use crate::site::{NotSaved, SiteChange, checked_address, find, save};
use crate::views::{SiteInput, SiteView};

pub(super) fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_content_site"))
        .description("Read where the project's site shows its articles: the article address with {slug} in place of the slug, or null.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(super) fn save_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("update_content_site"))
        .description("Set the article address, a URL on the project domain with {slug} where each article's slug goes, for example https://example.com/blog/{slug}. Published articles then carry their address in the content API, webhook events and structured data. Null clears it. indexNow turns IndexNow on or off; turning it on needs the address and makes the key the site must serve at keyLocation.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .trim(&["articleAddress"])
}

/// Read where the site shows its articles
///
/// A project that never saved its site returns empty values.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/site",
    operation_id = "getContentSite",
    tag = "Content",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = SiteView))
)]
pub(super) async fn get_content_site(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SiteView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let site = find(&txn, project.id).await?;
    txn.rollback().await?;
    Ok(Json(SiteView::of(site)))
}

/// Save where the site shows its articles
///
/// Fields left out keep their value. The key of IndexNow is made once and kept, so the file on the site stays valid
/// when IndexNow is turned off and on again.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/content/site",
    operation_id = "updateContentSite",
    tag = "Content",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = SiteInput,
    responses((status = 200, description = "Successful response.", body = SiteView))
)]
pub(super) async fn update_content_site(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<SiteInput>,
) -> ApiResult<Json<SiteView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let address = input.article_address.map(|address| {
        let checked = address.map(|written| checked_address(&written, &project.domain));
        checked.transpose()
    });
    let change = SiteChange {
        address: address.transpose().map_err(Problem::bad_request)?,
        index_now: input.index_now,
    };
    let saved = save(&txn, project.id, &change, &new_key()?, cx.now()).await?;
    let saved = saved.map_err(|refused| match refused {
        NotSaved::Unfit(sentence) => Problem::bad_request(sentence),
        NotSaved::Busy => Problem::conflict(
            "content_site_changed",
            "The site changed while it was saved. Save it again.",
        ),
    })?;
    txn.commit().await?;
    Ok(Json(SiteView::of(Some(saved))))
}

/// A key nobody can guess, as search engines take it: 32 hexadecimal digits.
fn new_key() -> ApiResult<String> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).map_err(ApiError::internal)?;
    Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
}
