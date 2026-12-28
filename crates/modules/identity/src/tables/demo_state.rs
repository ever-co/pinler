// SPDX-License-Identifier: Apache-2.0
//! When a workspace of the demo was filled the last time.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "identity_demo_state")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    pub(crate) filled_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
