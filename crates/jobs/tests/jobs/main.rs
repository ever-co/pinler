// SPDX-License-Identifier: Apache-2.0
//! The worker against a real database: who gets a job, what a dead server leaves behind, and when a job comes back.
#![expect(
    clippy::expect_used,
    unreachable_pub,
    reason = "a test stops where it fails, and nobody links to it"
)]

mod claims;
mod crashes;
mod off;
mod prompt;
mod retries;
mod stopping;
mod support;
mod tasks;
