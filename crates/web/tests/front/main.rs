// SPDX-License-Identifier: Apache-2.0
//! The app host, asked as a browser does.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

mod boot;
mod calls;
mod demo_session;
mod files;
mod key_session;
mod links;
mod policy;
mod sign_out;
mod support;
mod workspaces;
