// SPDX-License-Identifier: Apache-2.0
//! Transactions for the suites of contracts, which must hold for a module on a database and for a fake in memory.

use std::any::Any;
use std::mem::take;
use std::sync::{Mutex, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::transaction::Transaction;

/// Where a suite gets the transactions from that it hands to a service.
#[async_trait]
pub trait Transactions: Send + Sync {
    /// What it hands out.
    type Transaction: Transaction;

    /// Begins one for the data of a workspace.
    async fn begin(&self, workspace: WorkspaceId) -> Self::Transaction;

    /// Keeps what was done in it.
    async fn keep(&self, transaction: Self::Transaction);

    /// Undoes what was done in it.
    async fn undo(&self, transaction: Self::Transaction);
}

type Step = Box<dyn FnOnce() + Send>;

/// A transaction in memory. What is not kept is undone when it is dropped, the last change first.
#[derive(Default)]
pub struct FakeTransaction {
    back: Mutex<Vec<Step>>,
}

impl FakeTransaction {
    /// Begins one.
    #[must_use]
    pub fn begin() -> Self {
        Self::default()
    }

    /// Keeps what was done.
    pub fn keep(self) {
        self.steps().clear();
    }

    /// Undoes what was done.
    pub fn undo(self) {
        drop(self);
    }

    /// Tells the transaction of a caller how a change is undone.
    ///
    /// A module on a real database can be tested with the fake of another module. Such a transaction has no place for the
    /// step, so the change of the fake stays also when that transaction is undone.
    pub fn on_undo(transaction: &dyn Transaction, step: impl FnOnce() + Send + 'static) {
        let any: &dyn Any = transaction;
        if let Some(fake) = any.downcast_ref::<Self>() {
            fake.steps().push(Box::new(step));
        }
    }

    fn steps(&self) -> std::sync::MutexGuard<'_, Vec<Step>> {
        self.back.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Transaction for FakeTransaction {}

impl std::fmt::Debug for FakeTransaction {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "FakeTransaction({} changes)", self.steps().len())
    }
}

impl Drop for FakeTransaction {
    fn drop(&mut self) {
        let steps = take(&mut *self.steps());
        for step in steps.into_iter().rev() {
            step();
        }
    }
}

/// Hands out [`FakeTransaction`]s.
#[derive(Debug, Clone, Copy, Default)]
pub struct FakeTransactions;

#[async_trait]
impl Transactions for FakeTransactions {
    type Transaction = FakeTransaction;

    async fn begin(&self, _: WorkspaceId) -> FakeTransaction {
        FakeTransaction::begin()
    }

    async fn keep(&self, transaction: FakeTransaction) {
        transaction.keep();
    }

    async fn undo(&self, transaction: FakeTransaction) {
        transaction.undo();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    struct Elsewhere;

    impl Transaction for Elsewhere {}

    fn write(seen: &Arc<Mutex<Vec<u8>>>, transaction: &dyn Transaction, value: u8) {
        seen.lock().expect("the list").push(value);
        let seen = Arc::clone(seen);
        FakeTransaction::on_undo(transaction, move || {
            assert_eq!(seen.lock().expect("the list").pop(), Some(value));
        });
    }

    #[test]
    fn what_is_not_kept_is_undone_the_last_change_first() {
        let seen = Arc::default();
        let kept = FakeTransaction::begin();
        write(&seen, &kept, 1);
        kept.keep();
        let dropped = FakeTransaction::begin();
        write(&seen, &dropped, 2);
        write(&seen, &dropped, 3);
        drop(dropped);
        let undone = FakeTransaction::begin();
        write(&seen, &undone, 4);
        undone.undo();
        write(&seen, &Elsewhere, 5);
        assert_eq!(*seen.lock().expect("the list"), [1, 5]);
    }
}
