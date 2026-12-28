// SPDX-License-Identifier: Apache-2.0
//! The tables of this module, as its code asks for them.

pub(crate) mod conversation;
pub(crate) mod kinds;
pub(crate) mod message;
pub(crate) mod panel;

use ever_pinler_core::name::TableName;
use ever_pinler_db::TableDecl;

/// The tables in the order they are made: a table comes after every table it refers to.
pub(crate) fn declared() -> Vec<TableDecl> {
    let table = |name: &'static str| TableDecl::workspace(TableName::from_static(name));
    vec![
        table("chat_conversations").entity(conversation::Entity),
        table("chat_messages").entity(message::Entity),
        table("chat_panels").entity(panel::Entity),
    ]
}
