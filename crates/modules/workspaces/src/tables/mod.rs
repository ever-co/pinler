// SPDX-License-Identifier: Apache-2.0
//! The tables of this module, as its code asks for them.

pub(crate) mod digest;
pub(crate) mod invitation;
pub(crate) mod key;
pub(crate) mod member;

use ever_pinler_core::name::TableName;
use ever_pinler_core::principal::Role;
use ever_pinler_db::{NoPolicy, TableDecl};
use sea_orm::entity::prelude::*;

/// What somebody may do in a workspace, as the tables of members and invitations hold it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum RoleWord {
    #[sea_orm(string_value = "owner")]
    Owner,
    #[sea_orm(string_value = "editor")]
    Editor,
    #[sea_orm(string_value = "viewer")]
    Viewer,
}

impl From<RoleWord> for Role {
    fn from(word: RoleWord) -> Self {
        match word {
            RoleWord::Owner => Self::Owner,
            RoleWord::Editor => Self::Editor,
            RoleWord::Viewer => Self::Viewer,
        }
    }
}

impl From<Role> for RoleWord {
    fn from(role: Role) -> Self {
        match role {
            Role::Owner => Self::Owner,
            Role::Editor => Self::Editor,
            Role::Viewer => Self::Viewer,
        }
    }
}

pub(crate) fn declared() -> Vec<TableDecl> {
    let asked_first = |name: &'static str, reason: &str| {
        TableDecl::listed(
            TableName::from_static(name),
            NoPolicy::BeforeWorkspace,
            reason,
        )
    };
    let members = "It says which workspaces a person can work in.";
    let invitations =
        "Whoever opens a link does not know its workspace. It holds ids, a role and a digest.";
    let digests =
        "It says whose key a request carries, and in which workspaces a person made keys.";
    let keys = TableName::from_static("workspaces_integration_keys");
    vec![
        asked_first("workspaces_members", members).entity(member::Entity),
        asked_first("workspaces_invitations", invitations).entity(invitation::Entity),
        TableDecl::workspace(keys).entity(key::Entity),
        asked_first("workspaces_key_digests", digests).entity(digest::Entity),
    ]
}

#[cfg(test)]
mod tests;
