// SPDX-License-Identifier: Apache-2.0
//! A saved version of a text. The database refuses the server every change of it. One that nobody approved can go.

use sea_orm::entity::prelude::*;
use time::{Date, OffsetDateTime};

use super::kinds::StoredPurpose;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "templates_versions")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) item_id: Uuid,
    pub(crate) language: String,
    /// From 1, in its language.
    pub(crate) number: i32,
    pub(crate) purpose: StoredPurpose,
    pub(crate) subject: Json,
    pub(crate) preview: Json,
    pub(crate) blocks: Json,
    /// The state of the brand kit it was saved with. Nothing: the plain look, as long as a project has no kit.
    pub(crate) brand_id: Option<Uuid>,
    /// What the record it belongs to has of its own: name, logo, colour.
    pub(crate) brand_own: Json,
    pub(crate) fields: Vec<String>,
    /// The mark of everything a reader gets of it.
    pub(crate) mark: String,
    /// What the rules found when it was saved, and the day of the rules. Nothing where they did not look at it.
    pub(crate) findings: Option<Json>,
    pub(crate) rules_dated: Option<Date>,
    /// What it takes, in bytes, for the limit of its workspace.
    pub(crate) size: i32,
    /// Names the save, where the caller named it: the same key gives the same version.
    pub(crate) key: Option<String>,
    pub(crate) created_by: Json,
    pub(crate) created_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
