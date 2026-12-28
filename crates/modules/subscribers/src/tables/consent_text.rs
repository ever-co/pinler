// SPDX-License-Identifier: Apache-2.0
//! A text people agree to when they join an audience. The database refuses the server every change of it: another text is
//! another row.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "subscribers_consent_texts")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) audience_id: Uuid,
    pub(crate) language: String,
    /// From 1, in its language.
    pub(crate) number: i32,
    pub(crate) text: String,
    pub(crate) created_by: Json,
    pub(crate) created_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
