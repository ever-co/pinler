// SPDX-License-Identifier: Apache-2.0
//! A link that lets one person into a workspace, once.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::RoleWord;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "workspaces_invitations")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) role: RoleWord,
    /// SHA-256 of the token in the link. The token itself is nowhere.
    #[sea_orm(unique)]
    pub(crate) token_digest: Vec<u8>,
    pub(crate) created_by: Option<Uuid>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) ends_at: OffsetDateTime,
    pub(crate) accepted_by: Option<Uuid>,
    pub(crate) accepted_at: Option<OffsetDateTime>,
    pub(crate) revoked_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
