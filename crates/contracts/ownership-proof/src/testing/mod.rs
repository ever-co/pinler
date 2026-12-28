// SPDX-License-Identifier: Apache-2.0
//! What helps the tests of a proof and of what asks for one: the suite every proof passes and a proof in memory. Only
//! tests turn it on.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    clippy::panic,
    reason = "a suite stops at the first promise a proof does not keep"
)]

pub mod conformance;
pub mod fake;
