// SPDX-License-Identifier: Apache-2.0
//! Where the site of a project shows its articles. A project has one row, made by its first save.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "content_sites")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    pub(crate) workspace_id: Uuid,
    /// 1 after the first save. Every later save raises it.
    pub(crate) revision: i32,
    /// The address of an article, with `{slug}` in the place of its slug.
    pub(crate) article_address: Option<String>,
    pub(crate) index_now: bool,
    /// Made when IndexNow is first turned on, and kept from then on. The site shows it to everybody.
    pub(crate) index_now_key: Option<String>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
