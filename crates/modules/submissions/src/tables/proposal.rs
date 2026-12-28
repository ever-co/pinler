// SPDX-License-Identifier: Apache-2.0
//! The destinations people of a workspace propose for the catalog. They stay in the workspace: Pinler sends them nowhere.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::FoundKind;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "submissions_proposals")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) kind: FoundKind,
    /// The host of a site, or `owner/name` of a list, in lower case.
    pub(crate) key: String,
    pub(crate) url: String,
    /// What the destination takes, in the person's words.
    pub(crate) takes: Option<String>,
    /// The page with its rules.
    pub(crate) rules_url: Option<String>,
    pub(crate) proposed_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
