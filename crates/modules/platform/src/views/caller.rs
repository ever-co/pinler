// SPDX-License-Identifier: Apache-2.0
//! Who calls, and in which workspace.

use ever_pinler_core::principal::{Caller, CallerKind, Principal, Role, WorkspaceKind};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

/// The caller of this request.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Me)]
pub(crate) struct Me {
    /// The workspace the request works in.
    #[schema(inline)]
    workspace: WorkspaceView,
    /// What kind of caller.
    #[schema(inline)]
    caller: KindView,
    /// What the caller may do in the workspace. Null for a key and for a role of the demo; an assistant has the
    /// role of the person it works for.
    #[schema(required, inline)]
    role: Option<RoleView>,
    /// What an integration key may do. Empty for everybody else.
    scopes: Vec<String>,
    /// The person, when there is one.
    #[schema(required)]
    person_id: Option<Uuid>,
    /// When the workspace of a visitor ends. Null: it does not end.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required)]
    expires_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
struct WorkspaceView {
    id: Uuid,
    name: String,
    #[schema(inline)]
    kind: WorkspaceKindView,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum WorkspaceKindView {
    Operator,
    Personal,
    Team,
    Visitor,
    Demo,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum KindView {
    LocalOwner,
    Account,
    Visitor,
    OperatorKey,
    IntegrationKey,
    DemoRole,
    PublicLink,
    Assistant,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum RoleView {
    Viewer,
    Editor,
    Owner,
}

impl From<&Principal> for Me {
    fn from(principal: &Principal) -> Self {
        let workspace = &principal.workspace;
        let mut scopes = Vec::new();
        let mut expires_at = None;
        match &principal.caller {
            Caller::IntegrationKey { scopes: held, .. } => {
                scopes = held.iter().map(ToString::to_string).collect();
            }
            Caller::Visitor {
                expires_at: end, ..
            } => expires_at = *end,
            _ => {}
        }
        Self {
            workspace: WorkspaceView {
                id: workspace.id.uuid(),
                name: workspace.name.to_string(),
                kind: workspace.kind.into(),
            },
            caller: principal.kind().into(),
            role: principal.role().map(RoleView::from),
            scopes,
            person_id: principal.person().map(|person| person.id.0),
            expires_at,
        }
    }
}

impl From<WorkspaceKind> for WorkspaceKindView {
    fn from(kind: WorkspaceKind) -> Self {
        match kind {
            WorkspaceKind::Operator => Self::Operator,
            WorkspaceKind::Personal => Self::Personal,
            WorkspaceKind::Team => Self::Team,
            WorkspaceKind::Visitor => Self::Visitor,
            WorkspaceKind::Demo => Self::Demo,
        }
    }
}

impl From<CallerKind> for KindView {
    fn from(kind: CallerKind) -> Self {
        match kind {
            CallerKind::LocalOwner => Self::LocalOwner,
            CallerKind::Account => Self::Account,
            CallerKind::Visitor => Self::Visitor,
            CallerKind::OperatorKey => Self::OperatorKey,
            CallerKind::IntegrationKey => Self::IntegrationKey,
            CallerKind::DemoRole => Self::DemoRole,
            CallerKind::PublicLink => Self::PublicLink,
            CallerKind::Assistant => Self::Assistant,
        }
    }
}

impl From<Role> for RoleView {
    fn from(role: Role) -> Self {
        match role {
            Role::Viewer => Self::Viewer,
            Role::Editor => Self::Editor,
            Role::Owner => Self::Owner,
        }
    }
}
