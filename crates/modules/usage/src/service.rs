// SPDX-License-Identifier: Apache-2.0
//! The month of a workspace, for the operation of this module and for other modules.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::transaction::Transaction;
use ever_pinler_db::{TenantTxn, unanswered, workspaces};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_usage_api::{LARGEST_UNITS, MonthView, Reserve, Usage};

use crate::limits::Limits;
use crate::months;

pub(crate) struct UsageService(pub(crate) ModuleContext);

impl UsageService {
    /// The limit of the operator for the workspace of a transaction. A setting that cannot be read limits nobody by
    /// chance: it refuses. The name of the workspace is read in the same transaction, because runs that start together
    /// and each wait for a second connection would wait for each other.
    async fn limit(&self, txn: &TenantTxn) -> Answer<Option<u64>> {
        let limits = Limits::of(self.0.env());
        let limits = limits.map_err(|why| CallError::permanent("settings", why))?;
        let found = workspaces::by_id(txn, txn.scope().workspace()).await;
        let workspace = found.map_err(unanswered)?;
        let gone = || CallError::permanent("no_workspace", "the workspace is gone");
        Ok(limits.limit(&workspace.ok_or_else(gone)?))
    }
}

#[async_trait]
impl Usage for UsageService {
    async fn month(&self, call: &Call, _: Nothing) -> Answer<MonthView> {
        let scope = call.scope()?;
        let month = months::month_of(self.0.now());
        let txn = self.0.txn(&scope).await.map_err(unanswered)?;
        let limit = self.limit(&txn).await?;
        let found = months::read(&txn, &month).await.map_err(unanswered)?;
        let count = |count: i64| u64::try_from(count).unwrap_or_default();
        let (runs, additional) = found.map_or((0, 0), |row| {
            (count(row.metered_runs), count(row.additional_units))
        });
        Ok(MonthView::of(&month, runs, additional, limit))
    }

    async fn reserve(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        reserve: Reserve,
    ) -> Answer<bool> {
        reserve.check()?;
        let scope = call.scope()?;
        let txn = TenantTxn::of_caller(transaction).map_err(unanswered)?;
        if txn.scope() != &scope {
            let log = "the transaction is for another workspace than the call";
            return Err(CallError::permanent("other_workspace", log));
        }
        let limit = self.limit(txn).await?.unwrap_or(LARGEST_UNITS);
        if reserve.units > limit {
            return Ok(false);
        }
        let whole = |units: u64| i64::try_from(units).unwrap_or(i64::MAX);
        let month = months::month_of(self.0.now());
        let counted = months::reserve(txn, &month, whole(reserve.units), whole(limit)).await;
        counted.map_err(unanswered)
    }
}
