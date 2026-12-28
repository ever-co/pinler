// SPDX-License-Identifier: Apache-2.0
//! For tests: `visibility` in memory, and the suite the fake and the module both pass.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
mod fake;
mod named;

pub use fake::FakeVisibility;
pub use named::{FakeNamed, Followed, NamedBench, named_in_answers};
