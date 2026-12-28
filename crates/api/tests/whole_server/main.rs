// SPDX-License-Identifier: Apache-2.0
//! What a person or a day starts, on a server of this whole build. The tests of a module run it on a host of its own,
//! where a supplier is simply there; here a supplier is a plugin, and the host decides whose account it gets.
#![cfg(all(
    feature = "connections",
    feature = "mentions",
    feature = "platform",
    feature = "projects",
    feature = "public-tools",
    feature = "research",
    feature = "research-dataforseo",
    feature = "site-data",
    feature = "submissions",
    feature = "usage",
    feature = "visibility"
))]
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops at the first thing that is not as it set it up"
)]

mod answers;
mod chains;
#[cfg(feature = "delivery")]
mod delivery;
#[cfg(feature = "full")]
mod demo;
#[cfg(feature = "full")]
mod gaps;
mod keywords;
#[cfg(all(feature = "ownership-dns", feature = "ownership-meta"))]
mod ownership;
#[cfg(all(feature = "research-page-audit", feature = "rule-answer-structure"))]
mod page_audit;
mod research;
mod server;
mod supplier;
mod suppliers;
#[cfg(feature = "full")]
mod wrong_forms;
