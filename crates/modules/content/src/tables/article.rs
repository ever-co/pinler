// SPDX-License-Identifier: Apache-2.0
//! The article of a headline, as its latest version stands.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::{ArticleOrigin, ArticleState};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "content_articles")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) headline_id: Uuid,
    pub(crate) title: String,
    pub(crate) slug: String,
    pub(crate) meta_description: String,
    pub(crate) markdown: String,
    pub(crate) sources: Vec<String>,
    /// The picture above it, with what its licence asks to show.
    pub(crate) cover: Option<Json>,
    /// The mini-tool that runs in it.
    pub(crate) tool: Option<Json>,
    pub(crate) language: String,
    /// What the checks found when this version was saved or somebody last asked to approve it.
    pub(crate) checks: Json,
    pub(crate) state: ArticleState,
    pub(crate) origin: ArticleOrigin,
    pub(crate) revision: i32,
    pub(crate) content_hash: String,
    /// The hash a person approved. It is the hash of the content, or there is no approval.
    pub(crate) approved_hash: Option<String>,
    pub(crate) approved_at: Option<OffsetDateTime>,
    /// The version sites read. Later changes stay unpublished until someone publishes again.
    pub(crate) published_revision: Option<i32>,
    pub(crate) published_at: Option<OffsetDateTime>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
