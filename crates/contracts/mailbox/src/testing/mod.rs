// SPDX-License-Identifier: Apache-2.0
//! For tests: the suite every mailbox passes.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    clippy::panic,
    reason = "only tests use this module, and a test stops where it fails"
)]

mod bench;
pub mod conformance;
mod reading;
mod run;
mod words;

pub use bench::{AnswersIn, Attached, Bench, Letters, ProvenBy, Returned, Says, Words, Written};

pub use crate::fake::Trouble;
