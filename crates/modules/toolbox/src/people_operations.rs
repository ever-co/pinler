// SPDX-License-Identifier: Apache-2.0
//! The operations on the switch of people search: reading it, and an owner turning it on with a purpose, or off.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_events::{AuditEntry, Door};
use ever_pinler_http::{ApiResult, Body};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote};

use crate::PEOPLE_SWITCHED;
use crate::people::{self, MOST_CHANGES, table::Model};
use crate::runs::starter_of;
use crate::views::{ToolboxPeopleChange, ToolboxPeopleSearch, ToolboxPeopleSearchChange};

pub(crate) fn get_people_search_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_people_search"))
        .no_outside_text()
        .description("Read whether people search is on in the workspace, the purpose an owner named for it, and who turned it on or off and when. While it is off, tools and jobs about persons are refused.")
        .hints(ToolHints::reads())
}

pub(crate) fn set_people_search_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("set_people_search"))
        .no_outside_text()
        .description("Turn people search on or off for the workspace. Only an owner may, and turning it on needs the purpose in a sentence. Each change is kept with who made it and when.")
        .hints(hints)
}

/// Read the switch of people search
#[utoipa::path(
    get,
    path = "/v1/toolbox/people-search",
    operation_id = "getPeopleSearch",
    responses((status = 200, description = "Whether people search is on, and its changes.", body = ToolboxPeopleSearch))
)]
pub(crate) async fn get_people_search(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
) -> ApiResult<Json<ToolboxPeopleSearch>> {
    let txn = cx.txn(&caller.scope()).await?;
    let answer = people_search_of(&txn).await?;
    txn.rollback().await?;
    Ok(Json(answer))
}

/// Turn people search on or off
///
/// Only an owner of the workspace. Turning it on needs the purpose in a sentence. Saying the same again changes nothing.
#[utoipa::path(
    put,
    path = "/v1/toolbox/people-search",
    operation_id = "setPeopleSearch",
    request_body = ToolboxPeopleSearchChange,
    responses((status = 200, description = "Whether people search is on, and its changes.", body = ToolboxPeopleSearch))
)]
pub(crate) async fn set_people_search(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Body(change): Body<ToolboxPeopleSearchChange>,
) -> ApiResult<Json<ToolboxPeopleSearch>> {
    let purpose = people::checked_purpose(change.on, change.purpose.as_deref())?;
    let txn = cx.txn(&caller.scope()).await?;
    let latest = people::changes(&txn, 1).await?;
    let latest = latest.first();
    let is_same =
        latest.is_some_and(|latest| latest.turned_on == change.on && latest.purpose == purpose);
    let is_off_already = latest.is_none() && !change.on && purpose.is_none();
    if !is_same && !is_off_already {
        let row = Model {
            id: cx.ids().next(),
            workspace_id: caller.0.workspace.id.uuid(),
            turned_on: change.on,
            purpose,
            changed_by: starter_of(&caller.0),
            changed_at: cx.now(),
        };
        people::add(&txn, row).await?;
        let entry =
            AuditEntry::by_caller(PEOPLE_SWITCHED, &caller.0, Door::Api).detail("on", change.on);
        cx.audit().write(&txn, entry).await?;
    }
    let answer = people_search_of(&txn).await?;
    txn.commit().await?;
    Ok(Json(answer))
}

async fn people_search_of(txn: &TenantTxn) -> Result<ToolboxPeopleSearch, DbErr> {
    let changes = people::changes(txn, MOST_CHANGES).await?;
    let latest = changes.first().filter(|latest| latest.turned_on);
    Ok(ToolboxPeopleSearch {
        on: latest.is_some(),
        purpose: latest.and_then(|latest| latest.purpose.clone()),
        changes: changes.into_iter().map(ToolboxPeopleChange::from).collect(),
    })
}
