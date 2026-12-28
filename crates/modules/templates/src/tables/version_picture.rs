// SPDX-License-Identifier: Apache-2.0
//! A picture a version shows. It is kept as long as the version is.

#![allow(
    clippy::struct_field_names,
    reason = "the row is made of three ids and nothing else"
)]

use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "templates_version_pictures")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) version_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) picture_id: Uuid,
}

impl ActiveModelBehavior for ActiveModel {}
