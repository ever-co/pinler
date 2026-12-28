// SPDX-License-Identifier: Apache-2.0
//! Whether the projects of a workspace are separate clients, one row once an owner said so.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::By;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "delivery_clients")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    pub(crate) separate: bool,
    pub(crate) changed_by: By,
    pub(crate) changed_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
