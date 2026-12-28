// SPDX-License-Identifier: Apache-2.0
//! When a project was compared last. With this the server can tell in the night whether anything changed, and nobody has to
//! write down that they changed something.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "people_compares")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    /// When the compare began to read.
    pub(crate) compared_at: OffsetDateTime,
    /// How many people and companies there were. Whoever was erased since leaves no other trace.
    pub(crate) counted: i64,
}

impl ActiveModelBehavior for ActiveModel {}
