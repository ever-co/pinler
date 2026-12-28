// SPDX-License-Identifier: Apache-2.0
//! The audiences a key signs people up for. It reaches no other one.

#![allow(
    clippy::struct_field_names,
    reason = "the row is made of ids and nothing else"
)]

use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "subscribers_signup_key_audiences")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) key_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) audience_id: Uuid,
}

impl ActiveModelBehavior for ActiveModel {}
