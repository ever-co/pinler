// SPDX-License-Identifier: Apache-2.0
//! What stands out in a text before somebody says yes to it. A check informs: it changes nothing, sends nothing and gives
//! no score. A finding that holds keeps the text from being approved until it is gone, the others are advice.

mod book;
pub(crate) mod links;
mod phrases;
mod rules;
mod said;
mod words;

#[cfg(test)]
mod tests;

pub(crate) use book::Book;
pub(crate) use rules::{About, Checked, Finding, check};
