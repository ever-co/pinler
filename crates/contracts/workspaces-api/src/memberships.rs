// SPDX-License-Identifier: Apache-2.0
//! Who works in which workspace.

use ever_pinler_core::contract;
use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::principal::{Role, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// A person and a workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Membership {
    /// The person.
    pub person: PersonId,
    /// The workspace.
    pub workspace: WorkspaceId,
}

/// How the owner of a personal workspace is called.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OwnerName {
    /// The name.
    pub name: String,
    /// The address. A visitor has none.
    pub email: Option<String>,
}

/// A workspace somebody can work in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PersonWorkspace {
    /// The workspace.
    pub workspace: Workspace,
    /// What the person may do in it.
    pub role: Role,
    /// Whose personal workspace it is. A workspace of the operator has no name of an owner.
    pub owner: Option<OwnerName>,
}

/// Somebody who works in a workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Member {
    /// The person.
    pub person: PersonId,
    /// How they are called.
    pub name: String,
    /// Their address.
    pub email: Option<String>,
    /// What they may do.
    pub role: Role,
    /// When they joined. A person to whom the workspace belongs never joined it.
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub joined_at: Option<OffsetDateTime>,
    /// Whether they can be taken out or leave. Not where the workspace belongs to them.
    pub removable: bool,
}

contract! {
    /// Members and their roles.
    pub trait Memberships = "workspaces.memberships" @ 1, Service {
        /// The role of a person in a workspace they joined. None for every other one, also for their own, which needs no
        /// membership: its person is the owner.
        fn role(Membership) -> Option<Role> as "role", resend Safe;
        /// The workspaces of a person: their own first, then those they joined, in the order of joining. Nobody has an
        /// empty list except a person `identity` does not know.
        fn workspaces_of(PersonId) -> Vec<PersonWorkspace> as "workspaces-of", resend Safe;
        /// The people of a workspace: those to whom it belongs first, then those who joined, in the order of joining.
        fn people_of(WorkspaceId) -> Vec<Member> as "people-of", resend Safe;
    }
}
