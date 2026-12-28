// SPDX-License-Identifier: Apache-2.0
//! Which key a request carries. A row is written with its key and goes with it. The text of a key is nowhere.

use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "subscribers_key_routes")]
pub(crate) struct Model {
    /// SHA-256 of the key.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) digest: Vec<u8>,
    #[sea_orm(unique)]
    pub(crate) key_id: Uuid,
    pub(crate) workspace_id: Uuid,
}

impl ActiveModelBehavior for ActiveModel {}
