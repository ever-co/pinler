// SPDX-License-Identifier: Apache-2.0
//! What an entry of the list is found by: a mark for each address and each id the person had when it was noted, or one for
//! the domain of a company.

use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "delivery_block_marks")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) mark: Vec<u8>,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) block_id: Uuid,
}

impl ActiveModelBehavior for ActiveModel {}
