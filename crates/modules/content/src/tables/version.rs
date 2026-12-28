// SPDX-License-Identifier: Apache-2.0
//! A saved version of an article. Its text never changes.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::ArticleOrigin;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "content_article_versions")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) article_id: Uuid,
    pub(crate) revision: i32,
    pub(crate) title: String,
    pub(crate) slug: String,
    pub(crate) meta_description: String,
    pub(crate) markdown: String,
    pub(crate) sources: Vec<String>,
    pub(crate) cover: Option<Json>,
    pub(crate) tool: Option<Json>,
    pub(crate) origin: ArticleOrigin,
    pub(crate) content_hash: String,
    /// When a person approved exactly this text, so that it keeps its approval when it comes back.
    pub(crate) approved_at: Option<OffsetDateTime>,
    pub(crate) created_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
