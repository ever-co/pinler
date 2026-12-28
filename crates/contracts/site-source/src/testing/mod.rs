// SPDX-License-Identifier: Apache-2.0
//! For tests: the suite every source passes, and a source plugin built as the host builds it.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
pub mod plugin;
