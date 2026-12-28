// SPDX-License-Identifier: Apache-2.0
//! A headline of the plan, with the research it was suggested from or the story it reports on.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::{HeadlineOrigin, HeadlineState, SourceKind};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "content_headlines")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) headline: String,
    pub(crate) slug: String,
    /// The words without case, punctuation and years. Two open headlines never share it.
    pub(crate) text_key: String,
    pub(crate) brief: Option<String>,
    pub(crate) keyword: Option<String>,
    pub(crate) origin: HeadlineOrigin,
    pub(crate) state: HeadlineState,
    pub(crate) prioritized: bool,
    pub(crate) scheduled_at: Option<OffsetDateTime>,
    pub(crate) decided_at: Option<OffsetDateTime>,
    /// The research a suggestion comes from: the run, the kind of finding and what it said.
    pub(crate) evidence_run_id: Option<Uuid>,
    pub(crate) evidence_kind: Option<String>,
    pub(crate) evidence_keyword: Option<String>,
    pub(crate) volume: Option<f64>,
    pub(crate) difficulty: Option<f64>,
    pub(crate) intent: Option<String>,
    pub(crate) competitor: Option<String>,
    pub(crate) competitor_position: Option<f64>,
    pub(crate) score: Option<f64>,
    /// The story or the video the article is written from.
    pub(crate) source_kind: Option<SourceKind>,
    pub(crate) source_url: Option<String>,
    pub(crate) source_title: Option<String>,
    pub(crate) source_publisher: Option<String>,
    pub(crate) source_published_at: Option<OffsetDateTime>,
    pub(crate) source_run_id: Option<Uuid>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
