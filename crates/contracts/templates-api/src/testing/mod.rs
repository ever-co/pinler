// SPDX-License-Identifier: Apache-2.0
//! For tests: a fake of the brand kits, and the suite that fake and module both pass.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod brands;
mod fake;

pub use fake::FakeBrands;
