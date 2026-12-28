// SPDX-License-Identifier: Apache-2.0
//! The module in a running host: its routes behind the guard, its job in the worker, and its rows in a database.
#![expect(
    clippy::expect_used,
    clippy::panic,
    unreachable_pub,
    reason = "a test stops where it fails, and nobody links to it"
)]

mod access;
mod accounts;
mod installation;
mod life;
mod support;
mod switches;
