// SPDX-License-Identifier: Apache-2.0
//! What Pinler follows by itself begins again once a workspace switched the module on: the checks of the entries, the
//! readings of the pages with a badge or a link back, and the weekly looks for new destinations.

use ever_pinler_core::async_trait;
use ever_pinler_db::TenantTxn;
use ever_pinler_jobs::JobError;
use ever_pinler_module_api::{ModuleContext, Resume};
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _};

use crate::summary::CLOSED;
use crate::tables::entry;
use crate::{discovery, link_back, schedule};

pub(crate) struct BeginAgain;

#[async_trait]
impl Resume for BeginAgain {
    async fn resume(&self, cx: &ModuleContext, txn: &TenantTxn) -> Result<(), JobError> {
        let open = entry::Entity::find()
            .filter(entry::Column::State.is_not_in(CLOSED))
            .all(txn.conn())
            .await?;
        schedule::begin_again(cx, txn, &open).await?;
        link_back::begin_again(cx, txn, &open).await?;
        discovery::begin_again(cx, txn).await?;
        Ok(())
    }
}
