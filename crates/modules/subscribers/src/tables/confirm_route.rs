// SPDX-License-Identifier: Apache-2.0
//! The links people confirm with. The text of a link is nowhere, only its digest.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "subscribers_confirm_routes")]
pub(crate) struct Model {
    /// SHA-256 of what stands in the link.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) digest: Vec<u8>,
    /// Names the mail that carries it.
    #[sea_orm(unique)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) membership_id: Uuid,
    /// The sign-up it confirms.
    pub(crate) signup_event_id: Uuid,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) ends_at: OffsetDateTime,
    pub(crate) used_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
