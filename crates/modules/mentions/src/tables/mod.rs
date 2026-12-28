// SPDX-License-Identifier: Apache-2.0
//! The tables of this module, as its code asks for them. Only this module reads them; references run only between them.

pub(crate) mod kinds;
pub(crate) mod page_check;
pub(crate) mod pitch;
pub(crate) mod prospect;
pub(crate) mod question_set;
pub(crate) mod reply;
pub(crate) mod settings;
pub(crate) mod thread;

use ever_pinler_core::name::TableName;
use ever_pinler_db::TableDecl;

/// The tables in the order they are made: a table comes after every table it refers to.
pub(crate) fn declared() -> Vec<TableDecl> {
    let table = |name: &'static str| TableDecl::workspace(TableName::from_static(name));
    vec![
        table("mentions_question_sets").entity(question_set::Entity),
        table("mentions_page_checks").entity(page_check::Entity),
        table("mentions_settings").entity(settings::Entity),
        table("mentions_prospects").entity(prospect::Entity),
        table("mentions_threads").entity(thread::Entity),
        table("mentions_pitches").entity(pitch::Entity),
        table("mentions_replies").entity(reply::Entity),
    ]
}

#[cfg(test)]
mod tests;
