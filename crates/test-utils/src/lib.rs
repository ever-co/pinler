// SPDX-License-Identifier: Apache-2.0
//! What the tests of every crate share: a database of their own, a clock that stands still, ids that count, and two
//! made-up workspaces.
//!
//! The tests run against a real Postgres. Without one they fail and never skip, so a green run means they ran.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this crate, and a test stops where it fails"
)]

mod database;
mod ledger;
mod made_up;
mod transaction;

pub use futures_util::future::join_all;

pub use database::{Addresses, OWNER_ROLE, RUNTIME_ROLE, TEST_DATABASE_URL, ThrowawayDatabase};
pub use ledger::{
    OldOperation, differences_to_old, is_old_sentence, misplaced_columns, old_operations,
};
pub use made_up::{CountedIds, TEST_NOW, call_in, operator_of, test_clock, two_workspaces};
pub use transaction::{FakeTransaction, FakeTransactions, Transactions};
