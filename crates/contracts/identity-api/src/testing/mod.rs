// SPDX-License-Identifier: Apache-2.0
//! For tests: the fake of this contract, people to fill it with, and the suite that fake and module both pass.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
mod fake;
mod made_up;

pub use fake::FakeIdentity;
pub use made_up::{person, person_bound_to, visitor};
