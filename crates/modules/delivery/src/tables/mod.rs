// SPDX-License-Identifier: Apache-2.0
//! The tables of this module, as the code asks for them.

pub(crate) mod block;
pub(crate) mod block_mark;
pub(crate) mod clients;
pub(crate) mod domain;
pub(crate) mod import_piece;
pub(crate) mod kinds;
pub(crate) mod records;
pub(crate) mod sender;
pub(crate) mod sender_pause;
pub(crate) mod settings;

use ever_pinler_core::name::TableName;
use ever_pinler_db::TableDecl;

use crate::blocks::marks;

/// The domains a project writes from, each with the records that prove it.
pub(crate) const DOMAINS: TableName = TableName::from_static("delivery_domains");
/// Who a project writes from.
pub(crate) const SENDERS: TableName = TableName::from_static("delivery_senders");
/// Why some of them are paused.
pub(crate) const SENDER_PAUSES: TableName = TableName::from_static("delivery_sender_pauses");
/// What a project chose about its mail.
pub(crate) const SETTINGS: TableName = TableName::from_static("delivery_settings");

/// Whether the projects of a workspace are separate clients.
pub(crate) const CLIENTS: TableName = TableName::from_static("delivery_clients");
/// Whom nobody writes to.
pub(crate) const BLOCKS: TableName = TableName::from_static("delivery_blocks");
/// What the entries of that list are found by.
pub(crate) const BLOCK_MARKS: TableName = TableName::from_static("delivery_block_marks");
/// Which pieces of lists from elsewhere were taken over.
pub(crate) const IMPORT_PIECES: TableName = TableName::from_static("delivery_import_pieces");

/// The tables in the order they are made: a table comes after every table it refers to.
pub(crate) fn declared() -> Vec<TableDecl> {
    vec![
        TableDecl::workspace(DOMAINS).entity(domain::Entity),
        TableDecl::workspace(SENDERS).entity(sender::Entity),
        TableDecl::workspace(SENDER_PAUSES).entity(sender_pause::Entity),
        TableDecl::workspace(SETTINGS).entity(settings::Entity),
        TableDecl::workspace(CLIENTS).entity(clients::Entity),
        marks::declared(),
        TableDecl::workspace(BLOCKS).entity(block::Entity),
        TableDecl::workspace(BLOCK_MARKS).entity(block_mark::Entity),
        TableDecl::workspace(IMPORT_PIECES).entity(import_piece::Entity),
    ]
}

#[cfg(test)]
mod tests;
