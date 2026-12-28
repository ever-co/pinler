// SPDX-License-Identifier: Apache-2.0
//! The text of answers as the module `visibility` reads it. Nothing here reads a clock, a setting or a database.
//!
//! - [`clean`]: an answer cleaned for reading, with the way back to the stored text.
//! - [`finds`]: where a name or a domain stands as whole words.
//! - [`passages`]: the candidates of an answer, the passages around each find.
//! - [`keys`]: names and queries as they are compared.
//! - [`refusals`]: answers that decline.

pub mod clean;
pub mod finds;
pub mod keys;
pub mod passages;
pub mod refusals;
