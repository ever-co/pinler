// SPDX-License-Identifier: Apache-2.0
//! For tests: the fake of this contract, and the suite that fake and module both pass.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
mod fake;
mod letters;
mod list;
mod post;
mod send;
pub mod sending;
mod walk;

pub use fake::FakeDelivery;
pub use letters::{Letters, finished, test_mark, test_record};
pub use post::{ServiceDoes, TakenMail};
