// SPDX-License-Identifier: Apache-2.0
//! The rules of a thread: what follows a pitch that went out, up to the page that names the product.

pub(crate) mod kinds;
pub(crate) mod notices;
pub(crate) mod placement;
pub(crate) mod refusals;
pub(crate) mod requests;
pub(crate) mod steps;
pub(crate) mod timing;
pub(crate) mod view;

#[cfg(test)]
mod tests;
