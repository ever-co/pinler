// SPDX-License-Identifier: Apache-2.0
//! For tests: the suite every research provider passes, in this program and through the JSON form.
//!
//! The bench of a provider names the cases it answers and plays the supplier behind it from recorded answers, so the
//! suite never calls out.
#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
