// SPDX-License-Identifier: Apache-2.0
//! For tests: the fake of this contract, and the suite that fake and module both pass.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
pub mod elsewhere;
mod fake;
mod rows;

pub use fake::FakeInbox;
