// SPDX-License-Identifier: Apache-2.0
//! The built program against stand-in servers on this computer.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test may stop where it fails"
)]

mod agents;
mod api;
mod everyday;
mod names;
mod sign_in;
mod support;
mod toolbox;
mod visibility;
