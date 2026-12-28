// SPDX-License-Identifier: Apache-2.0
//! For tests: the fake of this contract, and the suite that fake and module both pass.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
mod fake;
pub mod signup_conformance;

pub use fake::FakeSubscribers;
