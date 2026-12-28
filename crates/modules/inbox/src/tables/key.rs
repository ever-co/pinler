// SPDX-License-Identifier: Apache-2.0
//! The keys a workspace signs the addresses with that answers go to. An old one stays, because an answer may come months
//! after the mail.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "inbox_keys")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    /// Random, 0 to 65535. It stands in every address that was signed with the key, so it stays the same when the
    /// workspace moves into another one that has keys of its own.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) number: i32,
    /// Random, and sealed for the workspace.
    pub(crate) sealed: Vec<u8>,
    /// Whether new addresses are signed with it. One key is.
    pub(crate) used_for_new: bool,
    pub(crate) made_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
