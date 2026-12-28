// SPDX-License-Identifier: Apache-2.0
//! What the articles of a project are about. A project has one row, made by its first save.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::Period;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "content_settings")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    pub(crate) workspace_id: Uuid,
    /// 1 after the first save. Every later change raises it.
    pub(crate) revision: i32,
    pub(crate) audience: String,
    pub(crate) cover: Vec<String>,
    pub(crate) avoid: Vec<String>,
    pub(crate) excluded_competitors: Vec<String>,
    /// None follows the language of the project.
    pub(crate) language: Option<String>,
    pub(crate) pace_count: i32,
    pub(crate) pace_period: Period,
    pub(crate) autopilot: bool,
    pub(crate) nofollow_external_links: bool,
    pub(crate) followed_domains: Vec<String>,
    /// 0, 7 or 30.
    pub(crate) link_refresh_days: i32,
    pub(crate) link_refresh_due_at: Option<OffsetDateTime>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
