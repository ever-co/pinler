// SPDX-License-Identifier: Apache-2.0
//! What the last check of a site missed, sentence by sentence.

use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "projects_ownership_problems")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    /// Its place in the order of the check, from 0.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) position: i32,
    pub(crate) workspace_id: Uuid,
    pub(crate) text: String,
}

impl ActiveModelBehavior for ActiveModel {}
