// SPDX-License-Identifier: Apache-2.0
//! The workspaces of a person, and the people of a workspace.

use axum::Json;
use axum::extract::State;
use axum::http::header::CACHE_CONTROL;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::id::PersonId;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{
    ApiResult, Body, ModuleRouter, OperationPolicy, Path, routes, with_headers,
};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote};
use ever_pinler_workspaces_api::{KeyScope, Memberships as _};
use uuid::Uuid;

use super::NEVER_KEPT;
use crate::people::owner;
use crate::refusals::{NO_PERSON, no_member, unknown_member_id};
use crate::service::WorkspacesService;
use crate::views::{ChoiceView, DoneView, MemberView, RoleInput};

pub(super) fn router() -> ModuleRouter<ModuleContext> {
    let people = AccessRule::signed_in().browser_too();
    let readers = people.clone().integration(KeyScope::Read.name());
    // No assistant changes a role, takes somebody out or leaves for whom it works for.
    let changes = people.clone().a_person_decides_at("/");
    let anybody_leaves = changes.clone().viewers_too();
    let never_kept = [(CACHE_CONTROL, NEVER_KEPT)];
    ModuleRouter::new()
        .route(
            with_headers(routes!(list_workspaces), never_kept.clone()),
            OperationPolicy::new(people.clone(), super::chosen_in_a_browser()),
        )
        .route(
            with_headers(routes!(list_workspace_members), never_kept),
            OperationPolicy::new(readers, list_tool()),
        )
        .route(
            routes!(change_workspace_member_role),
            OperationPolicy::new(changes, super::chosen_in_a_browser()),
        )
        .route(
            routes!(remove_workspace_member),
            OperationPolicy::new(anybody_leaves, super::chosen_in_a_browser()),
        )
}

fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_workspace_members"))
        .description(
            "List the people who work in this workspace and their roles. Viewers only read, editors change everything but the member list, owners also invite and remove people. Invitations are made by an owner in the workspace, never by an agent.",
        )
        .hints(ToolHints::reads())
}

/// List the workspaces the signed-in person can work in
///
/// Their own workspace first, then the ones they joined by invitation. The web app names the chosen one in the
/// `X-Pinler-Workspace` header.
#[utoipa::path(
    get,
    path = "/v1/workspaces",
    operation_id = "listWorkspaces",
    responses((status = 200, description = "Workspaces and the person's role in each.", body = Vec<ChoiceView>))
)]
async fn list_workspaces(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
) -> ApiResult<Json<Vec<ChoiceView>>> {
    let person = caller.person_or(NO_PERSON)?.id;
    let call = cx.call(&caller.workspace);
    let choices = WorkspacesService(cx).workspaces_of(&call, person).await?;
    Ok(Json(choices.into_iter().map(ChoiceView::from).collect()))
}

/// List the people in the current workspace
///
/// The person whose personal workspace it is comes first and cannot be removed. Everyone else joined with an invitation.
#[utoipa::path(
    get,
    path = "/v1/workspace/members",
    operation_id = "listWorkspaceMembers",
    responses((status = 200, description = "Members and their roles.", body = Vec<MemberView>))
)]
async fn list_workspace_members(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
) -> ApiResult<Json<Vec<MemberView>>> {
    let call = cx.call(&caller.workspace);
    let service = WorkspacesService(cx);
    let people = service.people_of(&call, caller.workspace.id).await?;
    Ok(Json(people.into_iter().map(MemberView::from).collect()))
}

/// Change the role of someone who joined the current workspace
///
/// Owners only. Viewers read, editors change everything but the member list, owners also manage members and invitations.
/// The open invitations of an owner who gets another role stop working.
#[utoipa::path(
    patch,
    path = "/v1/workspace/members/{userId}",
    operation_id = "changeWorkspaceMemberRole",
    params(("userId" = String, Path, pattern = "^[A-Za-z0-9-]{16,64}$", description = "The person, as the list of members names them.")),
    request_body = RoleInput,
    responses((status = 200, description = "The member with the new role.", body = MemberView))
)]
async fn change_workspace_member_role(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(person): Path<String>,
    Body(input): Body<RoleInput>,
) -> ApiResult<Json<MemberView>> {
    check_member_id(&person)?;
    owner(&caller)?;
    let person = member_id(&person)?;
    let role = input.role.into();
    let changed = WorkspacesService(cx)
        .change_role(&caller, person, role)
        .await?;
    Ok(Json(changed.into()))
}

/// Remove someone from the current workspace, or leave it
///
/// An owner removes anyone who joined. Anyone who joined, a viewer included, may remove themselves. The open invitations
/// the person made stop working.
#[utoipa::path(
    delete,
    path = "/v1/workspace/members/{userId}",
    operation_id = "removeWorkspaceMember",
    params(("userId" = String, Path, pattern = "^[A-Za-z0-9-]{16,64}$", description = "The person, as the list of members names them.")),
    responses((status = 200, description = "The person no longer has access.", body = DoneView))
)]
async fn remove_workspace_member(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(person): Path<String>,
) -> ApiResult<Json<DoneView>> {
    check_member_id(&person)?;
    // A text that is no id is nobody here, so this is no attempt to leave.
    let Ok(person) = member_id(&person) else {
        owner(&caller)?;
        return Err(no_member().into());
    };
    WorkspacesService(cx).remove(&caller, person).await?;
    Ok(Json(DoneView::DONE))
}

/// Refuses a text that can be no id. One that can be and names nobody is a person who is no member.
fn check_member_id(id: &str) -> ApiResult<()> {
    let fits = (16..=64).contains(&id.len());
    let is_plain = id
        .bytes()
        .all(|one| one.is_ascii_alphanumeric() || one == b'-');
    if fits && is_plain {
        return Ok(());
    }
    Err(unknown_member_id().into())
}

/// Ids were longer texts once, and the document still allows them. Nobody has such a one any more.
fn member_id(id: &str) -> Result<PersonId, Problem> {
    let parsed = Uuid::parse_str(id).map_err(|_| no_member())?;
    Ok(PersonId(parsed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_can_be_no_id_is_refused_first() {
        assert!(check_member_id("01955000-0000-7000-8000-000000000001").is_ok());
        assert!(check_member_id("0123456789abcdef").is_ok());
        let long = "a".repeat(65);
        for wrong in [
            "",
            "0123456789abcde",
            "0123456789_abcdef",
            "ä123456789abcdef",
            &long,
        ] {
            let refused = check_member_id(wrong).expect_err(wrong);
            assert_eq!(refused.problem.message, "Unknown member id.", "{wrong}");
        }
    }
}
