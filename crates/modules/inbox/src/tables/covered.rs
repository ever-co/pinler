// SPDX-License-Identifier: Apache-2.0
//! When the answers to a sender were read, and through which mailbox. A figure of answers counts from there on, and says
//! "not measured" where there is nothing.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "inbox_covered")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) sender_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) mailbox_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) since: OffsetDateTime,
    /// Nothing while the mailbox still reads them. Then it is as far as the mailbox itself.
    pub(crate) until: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
