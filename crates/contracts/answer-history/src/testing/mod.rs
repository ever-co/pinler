// SPDX-License-Identifier: Apache-2.0
//! For tests: the suite every source of stored answers passes, in this program and through the JSON form.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
