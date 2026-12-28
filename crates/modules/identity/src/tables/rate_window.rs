// SPDX-License-Identifier: Apache-2.0
//! How often a network tried one path since the window began.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "identity_rate_windows")]
pub(crate) struct Model {
    /// A keyed hash of the network with the path.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) key: Vec<u8>,
    pub(crate) count: i32,
    pub(crate) began_at: OffsetDateTime,
    pub(crate) ends_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
