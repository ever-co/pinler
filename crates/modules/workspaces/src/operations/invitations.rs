// SPDX-License-Identifier: Apache-2.0
//! Links that let somebody into a workspace.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::CACHE_CONTROL;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::access::AccessRule;
use ever_pinler_http::{
    ApiResult, Body, ModuleRouter, OperationPolicy, Path, RateClass, routes, with_headers,
};
use ever_pinler_module_api::ModuleContext;
use uuid::Uuid;

use super::NEVER_KEPT;
use crate::service::WorkspacesService;
use crate::views::{
    InvitationView, IssuedInvitationView, JoinedView, PreviewView, RoleInput, TokenInput,
};

/// For answers that hold a token or were asked for with one.
const NO_STORE: &str = "no-store";

pub(super) fn router() -> ModuleRouter<ModuleContext> {
    let people = AccessRule::signed_in().browser_too();
    // Who works in a workspace is a person's to say, so no assistant invites, takes an invitation back or joins.
    let in_person = |rule: AccessRule| rule.a_person_decides_at("/");
    let inviters = in_person(people.clone().account_to("invite people"));
    let guests = people.clone().viewers_too();
    let joiners = in_person(guests.clone().account_to("join a workspace"));
    // The token of an invitation link could be guessed, so reading and taking one go at the pace of attempts.
    ModuleRouter::new()
        .route(
            with_headers(
                routes!(list_workspace_invitations),
                [(CACHE_CONTROL, NEVER_KEPT)],
            ),
            OperationPolicy::new(people.clone(), super::chosen_in_a_browser()),
        )
        .route(
            with_headers(routes!(invite_to_workspace), [(CACHE_CONTROL, NO_STORE)]),
            OperationPolicy::new(inviters, super::chosen_in_a_browser()),
        )
        .route(
            routes!(revoke_workspace_invitation),
            OperationPolicy::new(in_person(people), super::chosen_in_a_browser()),
        )
        .route(
            with_headers(
                routes!(preview_workspace_invitation),
                [(CACHE_CONTROL, NO_STORE)],
            ),
            OperationPolicy::new(guests, super::chosen_in_a_browser()).rate(RateClass::Attempt),
        )
        .route(
            routes!(accept_workspace_invitation),
            OperationPolicy::new(joiners, super::chosen_in_a_browser()).rate(RateClass::Attempt),
        )
}

/// List the invitations of the current workspace
///
/// Owners only. The newest 100, whatever their status. Links are shown once, when the invitation is made.
#[utoipa::path(
    get,
    path = "/v1/workspace/invitations",
    operation_id = "listWorkspaceInvitations",
    responses((status = 200, description = "Invitations, newest first.", body = Vec<InvitationView>))
)]
async fn list_workspace_invitations(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
) -> ApiResult<Json<Vec<InvitationView>>> {
    let now = cx.now();
    let listed = WorkspacesService(cx).invitations(&caller).await?;
    let views = listed.into_iter().map(|one| InvitationView::at(now, one));
    Ok(Json(views.collect()))
}

/// Make a one-time link to join the current workspace
///
/// Owners only. The link works once, for 7 days, for whoever opens it signed in. Pinler keeps only a hash of the token, so
/// the answer is the only place it appears. A workspace holds at most 50 open invitations.
#[utoipa::path(
    post,
    path = "/v1/workspace/invitations",
    operation_id = "inviteToWorkspace",
    request_body = RoleInput,
    responses((status = 201, description = "The invitation and its token.", body = IssuedInvitationView))
)]
async fn invite_to_workspace(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Body(input): Body<RoleInput>,
) -> ApiResult<(StatusCode, Json<IssuedInvitationView>)> {
    let now = cx.now();
    let role = input.role.into();
    let (made, token) = WorkspacesService(cx).invite(&caller, role).await?;
    let issued = IssuedInvitationView {
        invitation: InvitationView::at(now, made),
        token: token.reveal().to_owned(),
    };
    Ok((StatusCode::CREATED, Json(issued)))
}

/// Revoke an invitation that nobody used yet
///
/// Owners only. An invitation already used, revoked or expired is returned as it is.
#[utoipa::path(
    delete,
    path = "/v1/workspace/invitations/{invitationId}",
    operation_id = "revokeWorkspaceInvitation",
    params(("invitationId" = Uuid, Path, description = "The invitation.")),
    responses((status = 200, description = "The invitation after the change.", body = InvitationView))
)]
async fn revoke_workspace_invitation(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<InvitationView>> {
    let now = cx.now();
    let revoked = WorkspacesService(cx).revoke(&caller, id).await?;
    Ok(Json(InvitationView::at(now, revoked)))
}

/// Read what an invitation link offers before joining
///
/// The token travels in the body so it stays out of request logs.
#[utoipa::path(
    post,
    path = "/v1/invitations/preview",
    operation_id = "previewWorkspaceInvitation",
    request_body = TokenInput,
    responses((status = 200, description = "The workspace, the role and who sent the link.", body = PreviewView))
)]
async fn preview_workspace_invitation(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Body(input): Body<TokenInput>,
) -> ApiResult<Json<PreviewView>> {
    let offer = WorkspacesService(cx).preview(&caller, &input.token).await?;
    Ok(Json(offer.into()))
}

/// Join a workspace with an invitation link
///
/// The signed-in person joins with the role of the invitation, and the link stops working. It also stops working when
/// whoever made it is no owner any more. The person who joined with it is answered the same when they ask again, also
/// when they never got the first answer. Joining your own workspace, or one you already joined, is refused and leaves the
/// link usable.
#[utoipa::path(
    post,
    path = "/v1/invitations/accept",
    operation_id = "acceptWorkspaceInvitation",
    request_body = TokenInput,
    responses((status = 200, description = "The workspace joined and the role in it.", body = JoinedView))
)]
async fn accept_workspace_invitation(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Body(input): Body<TokenInput>,
) -> ApiResult<Json<JoinedView>> {
    let joined = WorkspacesService(cx).accept(&caller, &input.token).await?;
    let (workspace, role) = joined;
    Ok(Json(JoinedView::new(&workspace, role)))
}
