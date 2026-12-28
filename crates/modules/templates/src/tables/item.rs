// SPDX-License-Identifier: Apache-2.0
//! A template: a text with a name, in one language or in several.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::StoredKind;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "templates_items")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) kind: StoredKind,
    /// Empty for a text that belongs to a record of another module, which has the name there.
    pub(crate) name: String,
    /// The name without what a reader does not tell apart. Two that are in use never share it.
    pub(crate) name_key: String,
    pub(crate) description: String,
    pub(crate) goal: Option<String>,
    /// The language it was begun in. It is taken where nobody asked for one that is there.
    pub(crate) language: String,
    /// The module and the kind of the record it belongs to, such as `subscribers:audience`.
    pub(crate) owner_kind: Option<String>,
    pub(crate) owner_id: Option<Uuid>,
    /// Where it was taken from: a pack with its version, or the template it was copied from.
    pub(crate) origin: Option<Json>,
    /// Counts the changes, so that nobody overwrites one they did not see.
    pub(crate) revision: i32,
    pub(crate) archived_at: Option<OffsetDateTime>,
    pub(crate) created_by: Json,
    pub(crate) created_at: OffsetDateTime,
    /// The last change of it or of one of its texts.
    pub(crate) changed_by: Json,
    pub(crate) changed_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
