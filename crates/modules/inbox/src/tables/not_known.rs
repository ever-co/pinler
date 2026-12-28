// SPDX-License-Identifier: Apache-2.0
//! Mails a service brought whose question could not be answered yet: one of ours was still on its way and had no number. A
//! row says since when it is asked, and holds no word and no address of the mail.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "inbox_not_known")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    /// A hash of what the service calls the mail.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) key_hash: Vec<u8>,
    pub(crate) first_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
