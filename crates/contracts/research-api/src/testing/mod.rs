// SPDX-License-Identifier: Apache-2.0
//! For tests: `research.runs@1` read from a file, which keeps what it was asked and the events it sent.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

mod fake;
mod fixture;

pub use fake::{FakeResearch, SAMPLE};
