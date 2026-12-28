// SPDX-License-Identifier: Apache-2.0
//! The tags of a project. A tag is renamed here, and everybody who has it follows.

use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "people_tags")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    /// As whoever made it wrote it.
    pub(crate) name: String,
    /// In small letters. Two tags that differ only in capital letters are one.
    pub(crate) form: String,
}

impl ActiveModelBehavior for ActiveModel {}
