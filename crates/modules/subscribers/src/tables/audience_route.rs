// SPDX-License-Identifier: Apache-2.0
//! Whose audience a public id names. A row is written with its audience and goes with it.

#![allow(
    clippy::struct_field_names,
    reason = "the row is made of three ids and nothing else"
)]

use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "subscribers_audience_routes")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) public_id: String,
    pub(crate) workspace_id: Uuid,
    #[sea_orm(unique)]
    pub(crate) audience_id: Uuid,
}

impl ActiveModelBehavior for ActiveModel {}
