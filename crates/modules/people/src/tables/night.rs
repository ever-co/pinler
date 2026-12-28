// SPDX-License-Identifier: Apache-2.0
//! The workspaces with people. The server reads this without a workspace, so it says nothing else about them.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "people_nights")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    /// When the server asked last whether anybody changed there.
    pub(crate) looked_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
