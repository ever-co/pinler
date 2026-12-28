// SPDX-License-Identifier: Apache-2.0
//! The tool server against what the old one answered (`tests/golden/tools`): the door, the protocol and the answers of
//! a call, each row under its recorded name.
#![expect(
    clippy::expect_used,
    unreachable_pub,
    reason = "a test stops at the first thing that is not as it set it up"
)]

mod agents;
mod calls;
mod inputs;
mod record;
mod world;
