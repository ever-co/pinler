// SPDX-License-Identifier: Apache-2.0
//! The module in a running host, beside stand-ins of the projects, of the research data and of the audits: the recorded
//! answers of the old reports, saved views and agency reports, and the contract suite.
#![expect(
    clippy::expect_used,
    unreachable_pub,
    reason = "a test stops where it fails, and nobody links to it"
)]

mod agency;
mod contract;
mod names;
mod old_routes;
mod saved_views;
mod support;
mod world;
