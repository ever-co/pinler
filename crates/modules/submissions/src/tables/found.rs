// SPDX-License-Identifier: Apache-2.0
//! The destinations the weekly look found for a project that the catalog does not hold: sites the answers cite and
//! lists that prepared lists link to, each with when it was first and last seen.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::FoundKind;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "submissions_found")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) kind: FoundKind,
    /// The host of a site, or `owner/name` of a list, in lower case.
    pub(crate) key: String,
    pub(crate) url: String,
    /// How often the answers cite the site, or how many catalog lists link to the list.
    pub(crate) mentions: i64,
    pub(crate) first_seen_at: OffsetDateTime,
    pub(crate) last_seen_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
