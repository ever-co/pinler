// SPDX-License-Identifier: Apache-2.0
//! The tables of this module, as its code asks for them. Only this module reads them.
//!
//! The key of each begins with the workspace. No key refers to another one: a workspace that moves takes its rows along
//! table by table, and such a reference would stand in the way in the middle of it. The two references there are lead to
//! the id of a version alone. They keep a version as long as somebody approved it.

pub(crate) mod approval;
pub(crate) mod item;
pub(crate) mod kinds;
pub(crate) mod link;
pub(crate) mod link_count;
pub(crate) mod text;
pub(crate) mod version;
pub(crate) mod version_picture;

#[cfg(test)]
pub(crate) mod tests;

use ever_pinler_core::name::TableName;
use ever_pinler_db::TableDecl;

pub(crate) const ITEMS: TableName = TableName::from_static("templates_items");
pub(crate) const TEXTS: TableName = TableName::from_static("templates_texts");
pub(crate) const VERSIONS: TableName = TableName::from_static("templates_versions");
pub(crate) const VERSION_PICTURES: TableName = TableName::from_static("templates_version_pictures");
pub(crate) const APPROVALS: TableName = TableName::from_static("templates_approvals");
pub(crate) const LINKS: TableName = TableName::from_static("templates_links");
pub(crate) const LINK_COUNTS: TableName = TableName::from_static("templates_link_counts");

/// The tables in the order they are made.
pub(crate) fn declared() -> Vec<TableDecl> {
    vec![
        TableDecl::workspace(ITEMS).entity(item::Entity),
        TableDecl::workspace(TEXTS).entity(text::Entity),
        TableDecl::workspace(VERSIONS)
            .entity(version::Entity)
            .unchanging(),
        TableDecl::workspace(VERSION_PICTURES)
            .entity(version_picture::Entity)
            .frozen(),
        TableDecl::workspace(APPROVALS)
            .entity(approval::Entity)
            .frozen(),
        TableDecl::workspace(LINKS).entity(link::Entity),
        TableDecl::workspace(LINK_COUNTS).entity(link_count::Entity),
    ]
}
