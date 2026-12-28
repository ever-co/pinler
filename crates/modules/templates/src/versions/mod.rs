// SPDX-License-Identifier: Apache-2.0
//! The saved versions of a text. Nobody changes one, and the database refuses it to this server.

mod approve;
mod compare;
mod freeze;
mod read;
pub(crate) mod room;

pub(crate) use approve::{
    ask, covers, numbers_waiting, put_in_use, shown, stop_asking, take_back_question, waiting,
    withdraw,
};
pub(crate) use compare::{BlockChange, BlockKind, Other, Stretch, Told, What, compare};
pub(crate) use freeze::{MOST_VERSIONS, NotSaved, Save, freeze};
pub(crate) use read::{Head, LastWords, before, count, ended, find, find_all, last_words, list};
