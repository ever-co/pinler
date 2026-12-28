// SPDX-License-Identifier: Apache-2.0
//! For tests: the suite every mail provider passes.
//!
//! The bench of a provider stands in for its mail server, so the suite never sends a message anywhere else.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
