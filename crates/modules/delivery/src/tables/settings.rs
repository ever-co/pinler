// SPDX-License-Identifier: Apache-2.0
//! What a project chose about its mail, one row once somebody changed something.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::{By, Hours};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "delivery_settings")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    /// Newsletters leave out addresses several people read, such as `info@`.
    pub(crate) leave_out_shared: bool,
    /// The hours a new sender begins with.
    pub(crate) hours: Hours,
    pub(crate) changed_by: By,
    pub(crate) changed_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
