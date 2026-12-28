// SPDX-License-Identifier: Apache-2.0
//! The rules of assistants, without a database, a clock and any other module. A model never decides one of them: what a
//! plan allows is computed here before the first word from outside is read, and holds with a model that obeys every word
//! it reads.

pub mod addresses;
pub mod cost;
pub mod limits;
pub mod list;
pub mod plan;
pub mod reach;
pub mod topics;
pub mod words;
