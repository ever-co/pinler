// SPDX-License-Identifier: Apache-2.0
//! The old suppliers, played back to a new plugin.
//!
//! The files `tests/golden/extensions/old-*.json` hold every call the old code made in its tests: what a person asked,
//! the requests that went out, what the supplier answered, and the result or the failure. [`differences`] gives a
//! plugin the same question and the same answers. The plugin must send the same requests, each exactly once, and come
//! to the same result.
//!
//! ```ignore
//! let recording = include_str!("../../../../tests/golden/extensions/old-autocomplete.json");
//! let calls = old_calls(&[recording], "serpapi");
//! assert_eq!(calls.len(), 9);
//! assert_eq!(differences(&SerpApi, &calls).await, Vec::<String>::new());
//! ```
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    clippy::panic,
    reason = "only tests use this module, and a test stops at a recording it cannot read"
)]

mod engine;
mod old_calls;
mod replay;
mod run;

pub use engine::answer_for_no_project;
pub use old_calls::{OldCall, OldEnd, OldPlan, golden_plans, old_calls, old_listing, old_plans};
pub use replay::{Replay, Sent};
pub use run::{difference, differences, host_with, plan_differences, provider_with};
