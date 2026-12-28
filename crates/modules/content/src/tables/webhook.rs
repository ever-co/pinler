// SPDX-License-Identifier: Apache-2.0
//! The addresses of a project that hear when an article is published or taken down.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "content_webhooks")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    /// Its place among those of the project, from 1. A removed webhook has none.
    pub(crate) slot: Option<i32>,
    pub(crate) url: String,
    /// What it signs with, sealed. A removed webhook has none.
    pub(crate) sealed_secret: Option<Vec<u8>>,
    pub(crate) enabled: bool,
    /// The row of a removed webhook stays, because its deliveries name it.
    pub(crate) removed_at: Option<OffsetDateTime>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
