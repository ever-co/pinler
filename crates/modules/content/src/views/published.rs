// SPDX-License-Identifier: Apache-2.0
//! Published articles as the site of a project reads them.

use ever_pinler_db::DbErr;
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::OffsetDateTime;
use utoipa::openapi::Object;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::schema::{ObjectBuilder, Type};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::articles::{CoverView, ToolView, structured_data};
use crate::checks::word_count;
use crate::drafts::Draft;
use crate::publishing::{About, Published};
use crate::structured::StructuredArticle;
use crate::tables::headline;
use crate::tables::kinds::SourceKind;

/// What an article is about: a news story it was written from, a video it was written from, or a topic of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = PublishedArticleKind)]
pub(crate) enum ArticleKind {
    Article,
    News,
    Video,
}

impl ArticleKind {
    pub(crate) const fn of(headline: &headline::Model) -> Self {
        match headline.source_kind {
            None => Self::Article,
            Some(SourceKind::News) => Self::News,
            Some(SourceKind::Video) => Self::Video,
        }
    }

    pub(crate) const fn about(self) -> About {
        match self {
            Self::Article => About::Nothing,
            Self::News => About::A(SourceKind::News),
            Self::Video => About::A(SourceKind::Video),
        }
    }
}

fn kinds() -> Object {
    let unknown = json!("Use kind=article, kind=news or kind=video.");
    ObjectBuilder::new()
        .schema_type(Type::String)
        .enum_values(Some(["article", "news", "video"]))
        .extensions(Some(Extensions::from_iter([("x-message", unknown)])))
        .build()
}

/// Which published articles somebody wants.
#[derive(Debug, Clone, Copy, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct PublishedFilter {
    /// Only articles of this kind.
    #[param(schema_with = kinds)]
    pub(crate) kind: Option<ArticleKind>,
}

/// A published article at the version sites show.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PublishedArticleSummary)]
pub(crate) struct PublishedSummaryView {
    id: Uuid,
    kind: ArticleKind,
    slug: String,
    /// Its address on the site. Null while the project has not said where articles live.
    #[schema(required = true)]
    url: Option<String>,
    title: String,
    meta_description: String,
    language: String,
    #[schema(minimum = 1)]
    revision: i32,
    sources: Vec<String>,
    #[schema(required = true)]
    cover: Option<CoverView>,
    /// The name of its mini-tool. Null without one.
    #[schema(required = true)]
    tool_title: Option<String>,
    word_count: usize,
    /// When it was last published.
    #[serde(with = "ever_pinler_core::moment")]
    published_at: OffsetDateTime,
    /// When the published version was written.
    #[serde(with = "ever_pinler_core::moment")]
    updated_at: OffsetDateTime,
}

/// A published article with its body.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PublishedArticle)]
pub(crate) struct PublishedView {
    #[serde(flatten)]
    summary: PublishedSummaryView,
    markdown: String,
    #[schema(required = true)]
    tool: Option<ToolView>,
    /// The body as HTML, ready to stand in a page.
    html: String,
    #[schema(schema_with = structured_data)]
    json_ld: StructuredArticle,
}

impl PublishedSummaryView {
    pub(crate) fn of(published: &Published, url: Option<String>) -> Result<Self, DbErr> {
        let draft = Draft::of_version(&published.version)?;
        Ok(Self::with(published, &draft, url))
    }

    fn with(published: &Published, draft: &Draft, url: Option<String>) -> Self {
        let Published {
            article,
            version,
            headline,
        } = published;
        Self {
            id: article.id,
            kind: ArticleKind::of(headline),
            slug: draft.slug.clone(),
            url,
            title: draft.title.clone(),
            meta_description: draft.meta_description.clone(),
            language: article.language.clone(),
            revision: version.revision,
            sources: draft.sources.clone(),
            cover: draft.cover.clone().map(CoverView::from),
            tool_title: draft.tool.as_ref().map(|tool| tool.title.clone()),
            word_count: word_count(&draft.markdown),
            // The two columns of a publication change together, so the time is always there.
            published_at: article.published_at.unwrap_or(version.created_at),
            updated_at: version.created_at,
        }
    }
}

impl PublishedView {
    /// `draft` is the published version and `html` its body as sites show it.
    pub(crate) fn of(
        published: &Published,
        draft: Draft,
        url: Option<String>,
        html: String,
    ) -> Self {
        let json_ld = StructuredArticle::published(published, draft.cover.as_ref(), url.as_deref());
        Self {
            summary: PublishedSummaryView::with(published, &draft, url),
            markdown: draft.markdown,
            tool: draft.tool.map(ToolView::from),
            html,
            json_ld,
        }
    }
}
