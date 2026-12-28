// SPDX-License-Identifier: Apache-2.0
//! The client against small servers on this computer.
#![expect(clippy::expect_used, reason = "a test may stop where it fails")]

mod addresses;
mod answers;
mod certificates;
mod guard;
mod inside;
mod readers;
mod support;
mod wires;
