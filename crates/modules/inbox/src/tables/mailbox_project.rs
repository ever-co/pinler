// SPDX-License-Identifier: Apache-2.0
//! For which projects a mailbox is read, and when.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "inbox_mailbox_projects")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) mailbox_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) since: OffsetDateTime,
    /// Nothing while it is read for this project.
    pub(crate) until: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
