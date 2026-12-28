// SPDX-License-Identifier: Apache-2.0
//! Tells when the clicks of a connection fell. After its daily import of search data, the clicks of web search in the
//! newest 7 settled days are compared with the 7 before, both read in full; a fall by more than the workspace setting
//! sends `site-data.clicks.fell.v1` in the transaction that ends the import.

use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_jobs::JobError;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_site_data_api::ClicksFell;
use serde::Deserialize;

use crate::domain::days::Days;
use crate::domain::falls::{FELL_DAYS, fell_by, weeks};
use crate::settings::CLICKS_FELL_PERCENT;
use crate::store::search_days::{newest_settled, settled_search_days, web_clicks};
use crate::tables::setup::connection;

/// The setting of the workspace this check reads.
#[derive(Debug, Deserialize)]
struct Told {
    #[serde(default = "usual_fall")]
    clicks_fell_percent: u32,
}

const fn usual_fall() -> u32 {
    CLICKS_FELL_PERCENT
}

/// Sends the event when the clicks of the connection fell by more than its workspace allows.
pub(crate) async fn tell_if_fell(
    cx: &ModuleContext,
    txn: &TenantTxn,
    scope: &TenantScope,
    connection: &connection::Model,
) -> Result<(), JobError> {
    let Some(newest) = newest_settled(txn, &[connection.id]).await? else {
        return Ok(());
    };
    let (after, before) = weeks(newest);
    let both = Days {
        first: before.first,
        last: after.last,
    };
    if settled_search_days(txn, connection.id, both).await? < u64::from(2 * FELL_DAYS) {
        return Ok(());
    }
    let clicks = web_clicks(txn, connection.id, after).await?;
    let clicks_before = web_clicks(txn, connection.id, before).await?;
    let told: Told = cx.settings(scope).await?;
    let threshold = told.clicks_fell_percent;
    let Some(fell) = fell_by(clicks_before, clicks, threshold) else {
        return Ok(());
    };
    let event = ClicksFell {
        connection: connection.id,
        project: connection.project_id,
        from: after.first.to_string(),
        to: after.last.to_string(),
        clicks,
        clicks_before,
        fell_percent: fell,
        threshold_percent: threshold,
    };
    cx.events().emit(txn, &event).await?;
    Ok(())
}

#[cfg(test)]
mod tests;
