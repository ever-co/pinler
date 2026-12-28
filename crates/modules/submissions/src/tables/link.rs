// SPDX-License-Identifier: Apache-2.0
//! The links a project hands out to people outside its workspace: the shared results report and the listing badge.
//! The table is read before anyone knows the workspace, so it holds only what opens a link and whose it is.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::LinkUse;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "submissions_links")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) kind: LinkUse,
    /// The digest of the token of a report link, which is shown once; the id of a badge, which stands in public.
    pub(crate) secret: String,
    /// When a report link stops working. A badge works until it is turned off or replaced.
    pub(crate) expires_at: Option<OffsetDateTime>,
    pub(crate) created_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
