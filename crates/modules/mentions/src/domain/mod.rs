// SPDX-License-Identifier: Apache-2.0
//! The rules of the module as plain functions: no database, no network. They answer what the old rules answered, which
//! the case files in `tests/golden/mentions` hold.

#[cfg(test)]
mod old_rows;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the writing of a pitch by a model comes next")
)]
pub(crate) mod pitches;
pub(crate) mod product;
#[cfg(test)]
mod prospect_tests;
pub(crate) mod prospects;
pub(crate) mod questions;
pub(crate) mod reading;
pub(crate) mod reasons;
#[cfg(test)]
mod tests;
pub(crate) mod text;
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the replies and the follow-ups come next")
)]
pub(crate) mod threads;
mod words;
