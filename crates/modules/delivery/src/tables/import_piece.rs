// SPDX-License-Identifier: Apache-2.0
//! The pieces of lists from elsewhere that were taken over. A piece that is sent again is answered from here.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "delivery_import_pieces")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    /// The key it was sent with, one of its kind in a project.
    pub(crate) key: String,
    /// What its lines are known by. It says nothing about them.
    pub(crate) lines: Vec<u8>,
    /// How many of them the list did not have.
    pub(crate) new: i64,
    /// How many messages waited for these people.
    pub(crate) stopped: i64,
    pub(crate) taken_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
