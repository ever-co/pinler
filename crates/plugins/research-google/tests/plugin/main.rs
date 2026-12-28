// SPDX-License-Identifier: Apache-2.0
//! The two suppliers beside what Google answered the old app. No call leaves the tests.

#![expect(
    clippy::expect_used,
    reason = "a helper of a test ends the test when something it needs is missing"
)]

mod conformance;
mod manifest;
mod reports;
mod source;
mod support;
