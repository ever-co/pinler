// SPDX-License-Identifier: Apache-2.0
//! Somebody who joined a workspace. The person whose personal workspace it is has no row.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::RoleWord;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "workspaces_members")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) person_id: Uuid,
    pub(crate) role: RoleWord,
    pub(crate) invited_by: Option<Uuid>,
    pub(crate) created_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
