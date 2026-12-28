// SPDX-License-Identifier: Apache-2.0
//! Counts the statements a server sends, for a test that proves that an answer takes the same number of them however
//! many rows it is about.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::connection::Db;

/// The statements sent over connections, in their order. A copy shares the same list.
#[derive(Debug, Clone, Default)]
pub struct Sent(Arc<Mutex<Vec<String>>>);

impl Sent {
    /// The statements sent since the last time somebody asked, without what begins and ends a transaction.
    #[must_use]
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.list())
    }

    fn list(&self) -> MutexGuard<'_, Vec<String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Db {
    /// The same connections, which note every statement.
    #[must_use]
    pub(crate) fn noting(self, sent: &Sent) -> Self {
        let mut pool = self.pool().clone();
        let sent = sent.clone();
        pool.set_metric_callback(move |info| sent.list().push(info.statement.sql.clone()));
        Self::new(pool)
    }
}
