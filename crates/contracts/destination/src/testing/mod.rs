// SPDX-License-Identifier: Apache-2.0
//! For tests: the suite every method passes, in this program and through the JSON form.
#![expect(
    clippy::panic,
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
pub mod made_up;
