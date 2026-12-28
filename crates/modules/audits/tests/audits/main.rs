// SPDX-License-Identifier: Apache-2.0
//! The module in a running host: a crawl of a made-up site through its routes and its jobs, and its rows in a database.
#![expect(
    clippy::expect_used,
    clippy::panic,
    unreachable_pub,
    reason = "a test stops where it fails, and nobody links to it"
)]

mod crawl;
mod document;
mod history_contract;
mod old_routes;
mod reading;
mod refusals;
mod support;
