// SPDX-License-Identifier: Apache-2.0
//! A key session that somebody signed out of before its cookie ended by itself.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "identity_ended_key_sessions")]
pub(crate) struct Model {
    /// A hash of the sealed cookie. Neither the cookie nor the key in it is anywhere.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) digest: Vec<u8>,
    /// When the cookie opens nothing any more, and the row says nothing new.
    pub(crate) ends_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
