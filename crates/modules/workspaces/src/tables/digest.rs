// SPDX-License-Identifier: Apache-2.0
//! Which key a request carries, and where the keys of a person are. A row is written with its key and goes with it.

use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "workspaces_key_digests")]
pub(crate) struct Model {
    /// SHA-256 of the key. The key itself is nowhere.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) digest: Vec<u8>,
    #[sea_orm(unique)]
    pub(crate) key_id: Uuid,
    pub(crate) workspace_id: Uuid,
    /// Who made it. The operator may give a person another workspace, and they still find the keys of the one before.
    pub(crate) person_id: Uuid,
}

impl ActiveModelBehavior for ActiveModel {}
