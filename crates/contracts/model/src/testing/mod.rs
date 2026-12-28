// SPDX-License-Identifier: Apache-2.0
//! For tests: the suite every model provider passes, in this program and through the JSON form, and a model that obeys
//! whatever a text asks of it.
//!
//! The bench of a provider plays the service behind it, from recorded answers, so the suite never calls out.
#![expect(
    clippy::expect_used,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
pub mod obeys;
