// SPDX-License-Identifier: Apache-2.0
//! The proof that the people of a workspace run the site of a project, as the last check found it.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

/// What proved it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum Method {
    /// The record of the domain.
    #[sea_orm(string_value = "dns")]
    Dns,
    /// The tag on the home page.
    #[sea_orm(string_value = "meta")]
    Meta,
}

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "projects_ownership")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    pub(crate) workspace_id: Uuid,
    /// Stands in the record and in the tag for everybody to read. It is made once and never changes.
    pub(crate) token: String,
    /// Empty while nothing proves it.
    pub(crate) method: Option<Method>,
    /// Since when the proof has held without a break.
    pub(crate) proven_at: Option<OffsetDateTime>,
    /// When a check last found the proof on the site. The last check could not look when it is older than that one.
    pub(crate) seen_at: Option<OffsetDateTime>,
    /// When a check last came to an end.
    pub(crate) checked_at: Option<OffsetDateTime>,
    /// When a check last began, which holds the next one back for a moment.
    pub(crate) asked_at: Option<OffsetDateTime>,
    pub(crate) created_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
