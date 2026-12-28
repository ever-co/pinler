// SPDX-License-Identifier: Apache-2.0
//! Who has which tag.

use sea_orm::entity::prelude::*;

use super::kinds::Subject;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "people_tagged")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) tag_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) subject: Subject,
    /// The id of the person or the company. Somebody has the tags of the id that is theirs. One that was merged into them
    /// keeps its own rows, so that the merge can be taken back.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) subject_id: Uuid,
    /// The project of the tag.
    pub(crate) project_id: Uuid,
}

impl ActiveModelBehavior for ActiveModel {}
