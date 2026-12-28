// SPDX-License-Identifier: Apache-2.0
//! For tests: `templates.comparisons@1` in memory, and the suite that the fake and the module `templates` both pass.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
mod fake;

pub use fake::FakeComparisons;
