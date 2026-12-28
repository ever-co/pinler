// SPDX-License-Identifier: Apache-2.0
//! The routes of every module, put together into the one API of a server.

mod clashes;
mod compose;
mod document;
mod plain;
mod routes;

pub use compose::compose;
pub use document::{document, published, to_text};
pub use routes::{Api, ApiProblems, ModuleRoutes, assemble};
