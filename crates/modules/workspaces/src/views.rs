// SPDX-License-Identifier: Apache-2.0
//! What the operations take and answer.

use ever_pinler_core::principal::{Role, Workspace};
use ever_pinler_workspaces_api::{Member, OwnerName, PersonWorkspace};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::invitations::{Offer, Sent};
use crate::tables::invitation;

/// Viewers only read. Editors change everything but the member list. Owners also manage members and invitations.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = WorkspaceRole)]
#[serde(rename_all = "lowercase")]
pub(crate) enum RoleView {
    Owner,
    Editor,
    Viewer,
}

impl From<Role> for RoleView {
    fn from(role: Role) -> Self {
        match role {
            Role::Owner => Self::Owner,
            Role::Editor => Self::Editor,
            Role::Viewer => Self::Viewer,
        }
    }
}

impl From<RoleView> for Role {
    fn from(role: RoleView) -> Self {
        match role {
            RoleView::Owner => Self::Owner,
            RoleView::Editor => Self::Editor,
            RoleView::Viewer => Self::Viewer,
        }
    }
}

/// The two members of an answer that name the owner.
fn named(owner: Option<OwnerName>) -> (Option<String>, Option<String>) {
    let Some(OwnerName { name, email }) = owner else {
        return (None, None);
    };
    (Some(name), email)
}

/// A workspace the signed-in person can work in.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = WorkspaceChoice)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChoiceView {
    /// The value to send in `X-Pinler-Workspace`.
    tenant: String,
    role: RoleView,
    /// The person whose personal workspace it is, or null for a workspace an operator set up.
    #[schema(required = true)]
    owner_name: Option<String>,
    #[schema(required = true)]
    owner_email: Option<String>,
}

impl From<PersonWorkspace> for ChoiceView {
    fn from(choice: PersonWorkspace) -> Self {
        let (owner_name, owner_email) = named(choice.owner);
        Self {
            tenant: choice.workspace.name.to_string(),
            role: choice.role.into(),
            owner_name,
            owner_email,
        }
    }
}

/// Somebody who works in a workspace.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = WorkspaceMember)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MemberView {
    user_id: String,
    name: String,
    email: String,
    role: RoleView,
    /// Null for the person whose personal workspace it is.
    #[schema(required = true)]
    #[serde(with = "ever_pinler_core::moment::option")]
    joined_at: Option<OffsetDateTime>,
    removable: bool,
}

impl From<Member> for MemberView {
    fn from(member: Member) -> Self {
        Self {
            user_id: member.person.to_string(),
            name: member.name,
            email: member.email.unwrap_or_default(),
            role: member.role.into(),
            joined_at: member.joined_at,
            removable: member.removable,
        }
    }
}

/// A role to give.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = WorkspaceRoleInput)]
#[serde(deny_unknown_fields)]
pub(crate) struct RoleInput {
    pub(crate) role: RoleView,
}

/// The answer to something that only has to be done.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = WorkspaceChangeDone)]
pub(crate) struct DoneView {
    status: bool,
}

impl DoneView {
    pub(crate) const DONE: Self = Self { status: true };
}

/// An invitation, without its link.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = WorkspaceInvitation)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InvitationView {
    id: Uuid,
    role: RoleView,
    status: InvitationStatus,
    #[serde(with = "ever_pinler_core::moment")]
    created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    expires_at: OffsetDateTime,
    #[schema(required = true)]
    #[serde(with = "ever_pinler_core::moment::option")]
    accepted_at: Option<OffsetDateTime>,
    /// Who made the link. Null when that person is gone.
    #[schema(required = true)]
    invited_by: Option<InviterView>,
    /// Who joined with it. Null until then, and when that person is gone.
    #[schema(required = true)]
    accepted_by: Option<InviterView>,
}

impl InvitationView {
    /// What became of an invitation depends on the time somebody asks.
    pub(crate) fn at(now: OffsetDateTime, sent: Sent) -> Self {
        let Sent { row, maker, user } = sent;
        Self {
            id: row.id,
            role: Role::from(row.role).into(),
            status: InvitationStatus::at(now, &row),
            created_at: row.created_at,
            expires_at: row.ends_at,
            accepted_at: row.accepted_at,
            invited_by: maker.map(InviterView::from),
            accepted_by: user.map(InviterView::from),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum InvitationStatus {
    Pending,
    Accepted,
    Revoked,
    Expired,
}

impl InvitationStatus {
    fn at(now: OffsetDateTime, row: &invitation::Model) -> Self {
        if row.accepted_at.is_some() {
            return Self::Accepted;
        }
        if row.revoked_at.is_some() {
            return Self::Revoked;
        }
        if row.ends_at <= now {
            return Self::Expired;
        }
        Self::Pending
    }
}

/// An invitation with the token of its link.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = IssuedWorkspaceInvitation)]
pub(crate) struct IssuedInvitationView {
    pub(crate) invitation: InvitationView,
    /// Shown once. The web app turns it into a link.
    pub(crate) token: String,
}

/// The token of an invitation link.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = InvitationTokenInput)]
#[serde(deny_unknown_fields)]
pub(crate) struct TokenInput {
    #[schema(pattern = "^[A-Za-z0-9_-]{43}$")]
    pub(crate) token: String,
}

/// What an invitation link offers.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = WorkspaceInvitationPreview)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PreviewView {
    tenant: String,
    role: RoleView,
    #[serde(with = "ever_pinler_core::moment")]
    expires_at: OffsetDateTime,
    /// Who sent it. A link ends with the person who made it, so it always stands there.
    #[schema(required = true)]
    invited_by: Option<InviterView>,
    /// The person whose personal workspace it is, or null for a workspace an operator set up.
    #[schema(required = true)]
    owner_name: Option<String>,
    #[schema(required = true)]
    owner_email: Option<String>,
    /// The account that joins, so somebody with several sees which one this is.
    #[schema(required = true)]
    joining_as: Option<InviterView>,
}

impl From<Offer> for PreviewView {
    fn from(offer: Offer) -> Self {
        let (owner_name, owner_email) = named(offer.owner);
        Self {
            tenant: offer.workspace.name.to_string(),
            role: offer.role.into(),
            expires_at: offer.ends_at,
            invited_by: Some(offer.sent_by.into()),
            owner_name,
            owner_email,
            joining_as: offer.guest.map(InviterView::from),
        }
    }
}

/// How a person is named to somebody who has to know who it is.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = WorkspaceInviter)]
pub(crate) struct InviterView {
    name: String,
    email: String,
}

impl From<OwnerName> for InviterView {
    fn from(sender: OwnerName) -> Self {
        Self {
            name: sender.name,
            email: sender.email.unwrap_or_default(),
        }
    }
}

/// A workspace somebody joined.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = JoinedWorkspace)]
pub(crate) struct JoinedView {
    tenant: String,
    role: RoleView,
}

impl JoinedView {
    pub(crate) fn new(workspace: &Workspace, role: Role) -> Self {
        Self {
            tenant: workspace.name.to_string(),
            role: role.into(),
        }
    }
}
