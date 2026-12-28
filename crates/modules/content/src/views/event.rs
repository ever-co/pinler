// SPDX-License-Identifier: Apache-2.0
//! What a webhook sends. Sites were written against it, so its members keep their names and their order.

use ever_pinler_db::DbErr;
use serde::Serialize;
use time::OffsetDateTime;
use uuid::Uuid;

use super::articles::{CoverView, ToolView};
use super::published::ArticleKind;
use crate::drafts::Draft;
use crate::publishing::Published;
use crate::tables::delivery;
use crate::tables::kinds::ArticleEvent;

/// One event about one article.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EventView {
    /// The id of the delivery. A repeat carries the same one.
    id: Uuid,
    event: ArticleEvent,
    #[serde(with = "ever_pinler_core::moment")]
    occurred_at: OffsetDateTime,
    project_id: Uuid,
    article: ToldView,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum ToldView {
    Published(Box<LiveView>),
    Unpublished(GoneView),
}

/// An article a site shows from now on.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LiveView {
    id: Uuid,
    kind: ArticleKind,
    slug: String,
    url: Option<String>,
    title: String,
    meta_description: String,
    markdown: String,
    html: String,
    language: String,
    revision: i32,
    sources: Vec<String>,
    cover: Option<CoverView>,
    tool: Option<ToolView>,
}

/// An article a site shows no more.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GoneView {
    id: Uuid,
    kind: ArticleKind,
    slug: String,
    url: Option<String>,
    revision: i32,
}

impl EventView {
    /// `html` is the body of the article as sites show it. An article that went is told without it.
    pub(crate) fn of(
        delivery: &delivery::Model,
        told: &Published,
        url: Option<String>,
        html: String,
    ) -> Result<Self, DbErr> {
        let article = match delivery.event {
            ArticleEvent::Published => {
                ToldView::Published(Box::new(LiveView::of(told, url, html)?))
            }
            ArticleEvent::Unpublished => ToldView::Unpublished(GoneView {
                id: told.article.id,
                kind: ArticleKind::of(&told.headline),
                slug: told.version.slug.clone(),
                url,
                revision: told.version.revision,
            }),
        };
        Ok(Self {
            id: delivery.id,
            event: delivery.event,
            occurred_at: delivery.created_at,
            project_id: delivery.project_id,
            article,
        })
    }
}

impl LiveView {
    fn of(told: &Published, url: Option<String>, html: String) -> Result<Self, DbErr> {
        let draft = Draft::of_version(&told.version)?;
        Ok(Self {
            id: told.article.id,
            kind: ArticleKind::of(&told.headline),
            slug: draft.slug,
            url,
            title: draft.title,
            meta_description: draft.meta_description,
            html,
            markdown: draft.markdown,
            language: told.article.language.clone(),
            revision: told.version.revision,
            sources: draft.sources,
            cover: draft.cover.map(CoverView::from),
            tool: draft.tool.map(ToolView::from),
        })
    }
}
