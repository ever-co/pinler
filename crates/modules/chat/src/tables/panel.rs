// SPDX-License-Identifier: Apache-2.0
//! Where a person keeps the chat on the screen, so the choice follows them to another browser.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::Place;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "chat_panels")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    /// Whose choice it is, as for a conversation.
    pub(crate) owner: String,
    pub(crate) place: Option<Place>,
    /// The width of the docked chat in CSS pixels.
    pub(crate) width: Option<i32>,
    /// The newest row of an owner is the one that counts: a workspace moved into another may bring a second.
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
