// SPDX-License-Identifier: Apache-2.0
//! For tests: a made-up project whose numbers were worked out by hand, a fake that holds it, and the suite that the fake
//! and the module both pass.
//!
//! ```
//! use ever_pinler_attribution_api::Goals as _;
//! use ever_pinler_attribution_api::testing::{FakeGoals, PROJECT};
//! use ever_pinler_test_utils::{call_in, two_workspaces};
//!
//! # tokio::runtime::Runtime::new().unwrap().block_on(async {
//! let [acme, _] = two_workspaces();
//! let goals = FakeGoals::acme(acme.id);
//! let goal = goals.project_goal(&call_in(&acme), PROJECT).await.unwrap();
//! assert_eq!(goal.unwrap().so_far.value(), Some(26));
//! # });
//! ```
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    clippy::panic,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
mod fake;
mod made_up;
mod numbers;

pub use fake::FakeGoals;
pub use made_up::{
    MadeGoal, MadeResult, MadeSent, MadeSnapshot, MadeUp, MadeVerdict, MadeWay, PROJECT, People,
    State, amount, goal_id, group_id, person, record, result_id, snapshot_id, version,
};
