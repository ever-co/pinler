// SPDX-License-Identifier: Apache-2.0
//! The draft of a template in one language, and which version of it is in use.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "templates_texts")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) item_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) language: String,
    pub(crate) subject: Json,
    pub(crate) preview: Json,
    pub(crate) blocks: Json,
    /// What it takes, in bytes, for the limit of its workspace.
    pub(crate) size: i32,
    /// Counts the saves, so that nobody overwrites one they did not see.
    pub(crate) revision: i32,
    /// The version that may be sent.
    pub(crate) approved_version_id: Option<Uuid>,
    /// The version somebody asks a yes for. Nothing: no text of this language waits.
    pub(crate) asked_version_id: Option<Uuid>,
    /// The version of another language this text was translated from.
    pub(crate) made_from_version_id: Option<Uuid>,
    /// What a model wrote, when this draft is a proposal of one that nobody changed since.
    pub(crate) suggested_by: Option<Uuid>,
    pub(crate) changed_by: Json,
    pub(crate) changed_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
