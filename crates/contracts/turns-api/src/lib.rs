// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `turns`, `turns.list@1`.
//!
//! A row in "Your turn" is one decision that waits for a person, with one button. The module that owns the record opens
//! the row in the transaction that makes the record wait, and closes it in the one that ends the waiting, so no row
//! outlives its reason. Each kind of row is declared once, as a [`TurnForm`]: its sentence, its button, who may decide.
//!
//! A row is a help and never the only way to a page: without the module `turns` everything goes on. With the feature
//! `testing` there is a fake in memory and the suite that the fake and the module both pass.

mod event;
mod form;
mod list;
mod sentence;
#[cfg(feature = "testing")]
pub mod testing;
mod turn;

pub use event::TurnClosed;
pub use form::{OrderGroup, TurnForm};
pub use list::{AskWaiting, CloseTurn, MAX_WAITING, OpenTurn, TurnsList, check_row, unknown_kind};
pub use sentence::{MAX_VALUES, VALUE_LENGTH};
pub use turn::{Closed, HowClosed, Turn, TurnId};
