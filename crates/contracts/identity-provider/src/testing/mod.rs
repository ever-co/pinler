// SPDX-License-Identifier: Apache-2.0
//! For tests: the suite every provider passes.
//!
//! The bench of a provider answers in place of the other server, so the suite runs over the recorded shapes of that server
//! and never calls out.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
