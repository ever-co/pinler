// SPDX-License-Identifier: Apache-2.0
//! The plugin on recorded answers of the supplier. No call leaves the test.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

mod conformance;
mod manifest;
mod market;
mod operations;
mod overview;
mod support;
