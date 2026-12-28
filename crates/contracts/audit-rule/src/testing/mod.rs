// SPDX-License-Identifier: Apache-2.0
//! What helps the tests of a plugin of rules. Only tests turn it on.
#![expect(
    clippy::expect_used,
    clippy::panic,
    clippy::missing_panics_doc,
    reason = "a suite stops at the first promise a plugin does not keep"
)]

pub mod conformance;
pub mod sample;
