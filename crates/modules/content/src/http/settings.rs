// SPDX-License-Identifier: Apache-2.0
//! What the articles of a project cover and avoid, and how often they are written.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_text_rules::address::is_domain_name;
use ever_pinler_text_rules::characters::trim;
use uuid::Uuid;

use super::{Opened, open, refused};
use crate::settings::{Choices, find, save};
use crate::views::{DOMAIN_NAMES, SettingsInput, SettingsView};

pub(super) fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_content_settings"))
        .description("Read who the articles are for, what they cover and avoid, the competitors they never name, and how many are written per day, week or month.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(super) fn save_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("save_content_settings"))
        .description("Save the content settings. Fields left out keep their value. A pace of 0 writes nothing on its own. Autopilot sends new suggestions straight to the queue.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .trim(&["audience", "cover[]", "avoid[]", "excludedCompetitors[]", "followedDomains[]"])
        .differs("followedDomains", "The operation reads each text as a host name and refuses a wrong one with the old sentence, so its schema names that format in place of the two lengths.")
        .differs("linkRefreshDays", "The three values stand in one list now and no longer in three shapes.")
}

/// Read what articles cover, what they avoid and how often they are written
///
/// A project that never saved its settings returns the defaults with revision 0.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/settings",
    operation_id = "getContentSettings",
    tag = "Content",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = SettingsView))
)]
pub(super) async fn get_content_settings(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SettingsView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let found = find(&txn, project.id).await?;
    txn.rollback().await?;
    Ok(Json(SettingsView::of(project.id, found)))
}

/// Save the content settings
///
/// Fields left out keep their value. Every real change raises the revision.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/content/settings",
    operation_id = "saveContentSettings",
    tag = "Content",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = SettingsInput,
    responses((status = 200, description = "Successful response.", body = SettingsView))
)]
pub(super) async fn save_content_settings(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(mut input): Body<SettingsInput>,
) -> ApiResult<Json<SettingsView>> {
    if let Some(domains) = input.followed_domains.take() {
        input.followed_domains = Some(domain_names(&domains)?);
    }
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let change = |choices: &mut Choices| input.write_into(choices);
    let saved = save(&txn, project.id, change, cx.now()).await?;
    let saved = saved.ok_or_else(changed_meanwhile)?;
    txn.commit().await?;
    Ok(Json(SettingsView::of(project.id, saved)))
}

/// The sites in lower case, without the spaces around them.
fn domain_names(written: &[String]) -> Result<Vec<String>, Problem> {
    let kept = written.iter().map(|name| trim(name).to_lowercase());
    let kept: Vec<String> = kept.collect();
    if kept.iter().all(|name| is_domain_name(name)) {
        return Ok(kept);
    }
    Err(refused("followedDomains", DOMAIN_NAMES))
}

pub(super) fn changed_meanwhile() -> Problem {
    Problem::conflict(
        "content_settings_changed",
        "The settings changed while they were saved. Save them again.",
    )
}
