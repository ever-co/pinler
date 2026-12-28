// SPDX-License-Identifier: Apache-2.0
//! The rules of a pitch: a message that asks whoever runs a page to name the product.

pub(crate) mod batch;
pub(crate) mod checks;
mod fence;
pub(crate) mod fields;
pub(crate) mod figures;
pub(crate) mod kinds;
pub(crate) mod links;
pub(crate) mod message;
pub(crate) mod offers;
pub(crate) mod prompt;
pub(crate) mod recipient;
pub(crate) mod refusals;
pub(crate) mod region;
pub(crate) mod reply;
pub(crate) mod sentences;
pub(crate) mod view;
pub(crate) mod writing;

#[cfg(test)]
mod tests;
