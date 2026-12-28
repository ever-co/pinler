// SPDX-License-Identifier: Apache-2.0
//! How a project sends mail, and whether the projects of the workspace are separate clients.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::contract::Nothing;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_delivery_api::OwnerInPerson;
use ever_pinler_events::{AuditEntry, Door};
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_projects_api::Projects;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{Opened, open, who};
use crate::access;

pub(crate) fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_delivery_settings"))
        .no_outside_text()
        .description("Read how this project sends mail: whether newsletters leave out addresses several people read, such as info@, and whether the projects of the workspace are separate clients.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

/// How a project sends mail.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DeliverySettings)]
pub(crate) struct SettingsView {
    /// Whether newsletters leave out addresses several people read, such as info@ and sales@. Letters may go there.
    leave_out_shared_addresses: bool,
    /// Whether the projects of the workspace are separate clients. A mail marked as spam and a "never again" that come
    /// while they are hold for their project alone.
    separate_clients: bool,
    /// How many entries of single projects would hold for all projects once they are no longer separate clients.
    entries_of_single_projects: u64,
    /// How many projects the workspace has.
    projects: u64,
}

async fn view(cx: &ModuleContext, caller: &Principal, opened: &Opened) -> ApiResult<SettingsView> {
    let list = opened.list();
    let leaves_out = list.leaves_out_shared(opened.project).await?;
    let separate_clients = list.are_separate().await?;
    let held = list.held_by_one().await?;
    let scope = TenantScope::of(caller);
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let projects = projects.count(&opened.call, Nothing {}).await?;
    Ok(SettingsView {
        leave_out_shared_addresses: leaves_out,
        separate_clients,
        entries_of_single_projects: held,
        projects,
    })
}

/// Get how a project sends mail
///
/// The choices of the project, and whether the projects of the workspace are separate clients.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/delivery/settings",
    operation_id = "getDeliverySettings",
    tag = "Delivery",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = SettingsView))
)]
pub(crate) async fn get_delivery_settings(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<SettingsView>> {
    let opened = open(&cx, &caller, id).await?;
    Ok(Json(view(&cx, &caller, &opened).await?))
}

/// What to change.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = DeliverySettingsInput)]
pub(crate) struct SettingsInput {
    /// Whether newsletters leave out addresses several people read, such as info@.
    leave_out_shared_addresses: bool,
}

/// Change how a project sends mail
///
/// Whether newsletters leave out addresses several people read. Letters may go there, because for a company it is often the
/// right address.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/delivery/settings",
    operation_id = "saveDeliverySettings",
    tag = "Delivery",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = SettingsInput,
    responses((status = 200, description = "Successful response.", body = SettingsView))
)]
pub(crate) async fn save_delivery_settings(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<SettingsInput>,
) -> ApiResult<Json<SettingsView>> {
    let by = who(&caller)?;
    let opened = open(&cx, &caller, id).await?;
    let leaves_out = input.leave_out_shared_addresses;
    let list = opened.list();
    let said = list.say_leave_out_shared(opened.project, leaves_out, by);
    if said.await? {
        let entry = AuditEntry::by_caller(access::SETTINGS_CHANGED, &caller, Door::Api)
            .detail("project", id.to_string())
            .detail("leaveOutSharedAddresses", leaves_out);
        cx.audit().write(&opened.txn, entry).await?;
    }
    let settings = view(&cx, &caller, &opened).await?;
    opened.txn.commit().await?;
    Ok(Json(settings))
}

/// Whether the projects are separate clients.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = SeparateClientsInput)]
pub(crate) struct SeparateInput {
    separate_clients: bool,
}

/// Say whether projects are separate clients
///
/// For an agency whose projects have nothing to do with each other. A mail marked as spam and a "never again" that come from
/// now on hold for their project alone, while a dead address, an erased person and a legal reason hold for all. What was
/// noted before keeps holding for all. Taken back, every entry holds for all projects again. It counts for the whole
/// workspace, and only an owner does it, in person.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/delivery/separate-clients",
    operation_id = "setSeparateClients",
    tag = "Delivery",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = SeparateInput,
    responses((status = 200, description = "Successful response.", body = SettingsView))
)]
pub(crate) async fn set_separate_clients(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<SeparateInput>,
) -> ApiResult<Json<SettingsView>> {
    let owner = OwnerInPerson::of(&caller)?;
    let opened = open(&cx, &caller, id).await?;
    let separate = input.separate_clients;
    let said = opened
        .list()
        .say_separate(separate, owner.actor().clone())
        .await?;
    if said {
        let entry = AuditEntry::by_caller(access::SEPARATED, &caller, Door::Api)
            .detail("separateClients", separate);
        cx.audit().write(&opened.txn, entry).await?;
    }
    let settings = view(&cx, &caller, &opened).await?;
    opened.txn.commit().await?;
    Ok(Json(settings))
}
