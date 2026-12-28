// SPDX-License-Identifier: Apache-2.0
//! The same person or the same company twice in a project. In the night after a change the project is compared and pairs are
//! proposed. Nothing is ever joined by it. Whoever merges two sees first what would stay, and can take it back for a while.

pub(crate) mod compare;
pub(crate) mod list;
pub(crate) mod nightly;
mod pairs;
pub(crate) mod preview;
#[cfg(test)]
mod tests;
pub(crate) mod undo;
