// SPDX-License-Identifier: Apache-2.0
//! The metered runs of the month. An attempt of a writing model is one paid run, under the same limit of the operator as
//! the runs of research. It is counted in the transaction that queues it, so an attempt over the limit never starts, and
//! it stays counted however it ends: the model may have been paid. A model on this computer is paid by nobody, so it
//! counts nothing.

use std::sync::Arc;

use ever_pinler_core::contract::{Call, Nothing};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiError, ApiResult};
use ever_pinler_model_api::DataPolicy;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_usage_api::{LIMIT_REACHED, MonthView, Reserve, Usage};

const UNREAD: &str =
    "The metered runs of this month could not be read, so no model was asked. Try again later.";
/// What one attempt counts.
pub(crate) const UNITS: u64 = 1;

/// The month one attempt counts in.
pub(crate) struct Count {
    call: Call,
    /// None for a model on this computer.
    usage: Option<Arc<dyn Usage>>,
}

impl Count {
    /// The count of an attempt with a model that sends the text there.
    pub(crate) async fn of(
        cx: &ModuleContext,
        scope: &TenantScope,
        call: &Call,
        data: &DataPolicy,
    ) -> ApiResult<Self> {
        let usage = match data {
            DataPolicy::ThisComputer => None,
            DataPolicy::Outside { .. } | DataPolicy::HostedByEver => {
                let usage = cx.service::<dyn Usage>(scope).await;
                Some(usage.map_err(|why| unread(why.to_string()))?)
            }
        };
        let call = call.clone();
        Ok(Self { call, usage })
    }

    /// The month before the attempt. None when the attempt counts nothing.
    pub(crate) async fn month(&self) -> ApiResult<Option<MonthView>> {
        let Some(usage) = &self.usage else {
            return Ok(None);
        };
        let month = usage.month(&self.call, Nothing {}).await;
        Ok(Some(month.map_err(|error| unread(error.log))?))
    }

    /// Counts the attempt with the transaction that queues it, or refuses it when the month has no run left.
    pub(crate) async fn reserve(&self, txn: &TenantTxn) -> ApiResult<()> {
        let Some(usage) = &self.usage else {
            return Ok(());
        };
        let fits = usage
            .reserve(&self.call, txn, Reserve { units: UNITS })
            .await;
        if fits.map_err(|error| unread(error.log))? {
            return Ok(());
        }
        Err(Problem::conflict("month_limit_reached", LIMIT_REACHED).into())
    }
}

fn unread(log: String) -> ApiError {
    ApiError::from(Problem::unavailable("month_unread", UNREAD)).log(log)
}
