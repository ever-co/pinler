// SPDX-License-Identifier: Apache-2.0
//! For tests: the suite every source-control host passes, in this program and through the JSON form.
//!
//! The bench of a host names a sample repository and plays the failures of the host from recorded answers or from
//! memory, so the suite never calls out.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
pub mod people;
