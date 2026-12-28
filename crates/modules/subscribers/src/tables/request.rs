// SPDX-License-Identifier: Apache-2.0
//! The sign-ups that were taken, by the name their caller gave each. One that comes twice is answered twice and done once.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::StoredOutcome;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "subscribers_requests")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    /// The key of the site it came with. Another part of Pinler has none, and stands here as an id of zeros.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) caller_id: Uuid,
    /// What the caller named it.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) name: String,
    /// SHA-256 of everything it said.
    pub(crate) content: Vec<u8>,
    /// What came of it. Nothing: what stood there as their address is none.
    pub(crate) outcome: Option<StoredOutcome>,
    pub(crate) created_at: OffsetDateTime,
    /// Until when the name stands for it.
    pub(crate) keep_until: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
