// SPDX-License-Identifier: Apache-2.0
//! The tables of this module, as its code asks for them.

pub(crate) mod index;
pub(crate) mod ownership;
pub(crate) mod problem;
pub(crate) mod project;

use ever_pinler_core::name::TableName;
use ever_pinler_db::{NoPolicy, TableDecl};

pub(crate) fn declared() -> Vec<TableDecl> {
    let before_workspace = "It names the workspace of a project to whoever holds only its id, and to the server the proofs to look at again.";
    let index = TableName::from_static("projects_index");
    vec![
        TableDecl::workspace(TableName::from_static("projects_projects")).entity(project::Entity),
        TableDecl::listed(index, NoPolicy::BeforeWorkspace, before_workspace).entity(index::Entity),
        TableDecl::workspace(TableName::from_static("projects_ownership"))
            .entity(ownership::Entity),
        TableDecl::workspace(TableName::from_static("projects_ownership_problems"))
            .entity(problem::Entity),
    ]
}

#[cfg(test)]
pub(crate) mod tests;
