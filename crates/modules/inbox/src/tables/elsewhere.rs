// SPDX-License-Identifier: Apache-2.0
//! Which records of other parts show in the inbox. What they say stays in their part.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "inbox_elsewhere")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) module: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) kind: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) record_id: Uuid,
    pub(crate) contact_id: Option<Uuid>,
    /// Whether it waits for us.
    pub(crate) waits: bool,
    pub(crate) changed_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
