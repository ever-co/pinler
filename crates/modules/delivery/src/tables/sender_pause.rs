// SPDX-License-Identifier: Apache-2.0
//! Why a sender is paused: one row for each reason. One that ends, such as a record of a domain that is there again, takes
//! only its own row, and the sender stays paused for as long as another is left.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::{By, PauseReason};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "delivery_sender_pauses")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) sender_id: Uuid,
    pub(crate) because: PauseReason,
    /// What a person reads beside it.
    pub(crate) note: Option<String>,
    pub(crate) paused_by: By,
    pub(crate) paused_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
