// SPDX-License-Identifier: Apache-2.0
//! The tables of this module, as the code asks for them.

pub(crate) mod conversation;
pub(crate) mod covered;
pub(crate) mod elsewhere;
pub(crate) mod key;
pub(crate) mod kinds;
pub(crate) mod mailbox;
pub(crate) mod mailbox_project;
pub(crate) mod message;
pub(crate) mod not_known;
pub(crate) mod sorting;
pub(crate) mod text;
pub(crate) mod words;

use ever_pinler_core::name::TableName;
use ever_pinler_db::TableDecl;

/// The conversations of a project with people.
pub(crate) const CONVERSATIONS: TableName = TableName::from_static("inbox_conversations");
/// The messages in them, without their texts.
pub(crate) const MESSAGES: TableName = TableName::from_static("inbox_messages");
/// What the messages say.
pub(crate) const TEXTS: TableName = TableName::from_static("inbox_texts");
/// How each answer was sorted.
pub(crate) const SORTINGS: TableName = TableName::from_static("inbox_sortings");
/// The keys by which a workspace knows the addresses it signed.
pub(crate) const KEYS: TableName = TableName::from_static("inbox_keys");
/// Where answers are read.
pub(crate) const MAILBOXES: TableName = TableName::from_static("inbox_mailboxes");
/// For which projects each mailbox is read.
pub(crate) const MAILBOX_PROJECTS: TableName = TableName::from_static("inbox_mailbox_projects");
/// When the answers to a sender were read.
pub(crate) const COVERED: TableName = TableName::from_static("inbox_covered");
/// Mails a service brings again, because nobody could say yet whether they answer one of ours.
pub(crate) const NOT_KNOWN: TableName = TableName::from_static("inbox_not_known");
/// Which records of other parts show.
pub(crate) const ELSEWHERE: TableName = TableName::from_static("inbox_elsewhere");

/// The tables in the order they are made: a table comes after every table it refers to.
pub(crate) fn declared() -> Vec<TableDecl> {
    vec![
        TableDecl::workspace(CONVERSATIONS).entity(conversation::Entity),
        TableDecl::workspace(MESSAGES).entity(message::Entity),
        TableDecl::workspace(TEXTS).entity(text::Entity),
        TableDecl::workspace(SORTINGS).entity(sorting::Entity),
        TableDecl::workspace(KEYS).entity(key::Entity),
        TableDecl::workspace(MAILBOXES).entity(mailbox::Entity),
        TableDecl::workspace(MAILBOX_PROJECTS).entity(mailbox_project::Entity),
        TableDecl::workspace(COVERED).entity(covered::Entity),
        TableDecl::workspace(NOT_KNOWN).entity(not_known::Entity),
        TableDecl::workspace(ELSEWHERE).entity(elsewhere::Entity),
    ]
}

#[cfg(test)]
pub(crate) mod tests;
