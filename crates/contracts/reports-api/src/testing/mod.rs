// SPDX-License-Identifier: Apache-2.0
//! For tests: `reports.project@1` in memory, a made-up report to fill it with, and the suite that the fake and the module
//! both pass.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
mod fake;

pub use fake::{FakeReports, made_up_gaps};
