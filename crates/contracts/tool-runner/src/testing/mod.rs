// SPDX-License-Identifier: Apache-2.0
//! For tests: the suite every tool runner passes, in this program and through the JSON form.
//!
//! The bench of a runner names the cases it answers and plays the services behind it, so the suite never calls out.
#![expect(
    clippy::panic,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
