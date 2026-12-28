// SPDX-License-Identifier: Apache-2.0
//! What helps the tests of a channel and of what delivers alerts: the suite every channel passes and a channel in
//! memory. Only tests turn it on.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "a suite stops at the first promise a channel does not keep"
)]

pub mod conformance;
pub mod fake;
