// SPDX-License-Identifier: Apache-2.0
//! What becomes of everything a workspace has, against a real database with the tables of the host and of a few invented
//! modules.
#![expect(
    clippy::expect_used,
    unreachable_pub,
    reason = "a test stops where it fails, and nobody links to it"
)]

mod build;
mod erase;
mod fill;
mod look;
mod person;
mod relocate;
mod support;
