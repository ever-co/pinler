// SPDX-License-Identifier: Apache-2.0
//! The templates of a project: found, listed, made, copied, renamed, archived and deleted.

mod change;
mod copy;
mod hold;
mod name;
mod read;

pub(crate) use change::{
    Archived, Changed, Changes, Moment, NewItem, archive, begin_draft, change, create, delete,
    is_as_made, restore,
};
pub(crate) use copy::copy_drafts;
pub(crate) use hold::{hold_after, hold_all, hold_each, hold_in};
pub(crate) use name::{free_name, name_key};
pub(crate) use read::{
    Filter, Goals, InLanguage, Line, Page, View, count_live, find, goals, lines_of, list,
    names_in_use,
};

/// How many templates a project has that are not archived. The texts of other parts do not count.
pub(crate) const MOST: u64 = 500;
