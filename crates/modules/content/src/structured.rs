// SPDX-License-Identifier: Apache-2.0
//! The structured data of an article, which a page can embed as it is. The published one says where the page is.

use ever_pinler_article_output::Cover;
use serde::Serialize;
use time::OffsetDateTime;

use crate::checks::word_count;
use crate::drafts::first_units;
use crate::publishing::Published;
use crate::tables::kinds::SourceKind;
use crate::tables::{article, headline};

/// Search engines read this much of a headline.
const HEADLINE_LENGTH: usize = 110;

/// The article in the words of schema.org.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StructuredArticle {
    #[serde(rename = "@context")]
    context: &'static str,
    #[serde(rename = "@type")]
    kind: &'static str,
    headline: String,
    description: String,
    in_language: String,
    #[serde(with = "ever_pinler_core::moment")]
    date_created: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    date_modified: OffsetDateTime,
    word_count: usize,
    #[serde(
        with = "ever_pinler_core::moment::option",
        skip_serializing_if = "Option::is_none"
    )]
    date_published: Option<OffsetDateTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    main_entity_of_page: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    keywords: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    citation: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    image: Option<Image>,
}

/// The picture above the article. The licence lets search engines show who to credit and where the terms are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Image {
    #[serde(rename = "@type")]
    kind: &'static str,
    url: String,
    width: u32,
    height: u32,
    credit_text: String,
    acquire_license_page: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    license: Option<String>,
}

impl StructuredArticle {
    pub(crate) fn of(
        row: &article::Model,
        cover: Option<&Cover>,
        headline: &headline::Model,
    ) -> Self {
        let is_news = headline.source_kind == Some(SourceKind::News);
        let keywords = headline.keyword.clone();
        Self {
            context: "https://schema.org",
            kind: if is_news {
                "NewsArticle"
            } else {
                "BlogPosting"
            },
            headline: first_units(&row.title, HEADLINE_LENGTH).to_owned(),
            description: row.meta_description.clone(),
            in_language: row.language.clone(),
            date_created: row.created_at,
            date_modified: row.updated_at,
            word_count: word_count(&row.markdown),
            date_published: row.published_at,
            url: None,
            main_entity_of_page: None,
            keywords: keywords.filter(|keyword| !keyword.is_empty()),
            citation: row.sources.clone(),
            image: cover.map(Image::of),
        }
    }

    /// The version sites show, with the address of its page once the project has one.
    pub(crate) fn published(
        Published {
            article,
            version,
            headline,
        }: &Published,
        cover: Option<&Cover>,
        url: Option<&str>,
    ) -> Self {
        let url = url.map(str::to_owned);
        Self {
            headline: first_units(&version.title, HEADLINE_LENGTH).to_owned(),
            description: version.meta_description.clone(),
            date_modified: version.created_at,
            word_count: word_count(&version.markdown),
            citation: version.sources.clone(),
            url: url.clone(),
            main_entity_of_page: url,
            ..Self::of(article, cover, headline)
        }
    }
}

impl Image {
    fn of(cover: &Cover) -> Self {
        let license = cover.license_url.clone();
        Self {
            kind: "ImageObject",
            url: cover.url.clone(),
            width: cover.width,
            height: cover.height,
            credit_text: cover.credit.clone(),
            acquire_license_page: cover.page.clone(),
            license: license.filter(|url| !url.is_empty()),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;
    use crate::tables::kinds::{ArticleOrigin, ArticleState, HeadlineOrigin, HeadlineState};

    const THEN: OffsetDateTime = datetime!(2026-03-02 09:00 UTC);

    fn article() -> article::Model {
        article::Model {
            id: Uuid::from_u128(1),
            workspace_id: Uuid::from_u128(2),
            project_id: Uuid::from_u128(3),
            headline_id: Uuid::from_u128(4),
            title: format!("{}\u{1f490} and more", "x".repeat(109)),
            slug: "gift-cards".to_owned(),
            meta_description: "About gift cards.".to_owned(),
            markdown: "Gift cards sell.".to_owned(),
            sources: Vec::new(),
            cover: None,
            tool: None,
            language: "en".to_owned(),
            checks: json!([]),
            state: ArticleState::Draft,
            origin: ArticleOrigin::Manual,
            revision: 1,
            content_hash: String::new(),
            approved_hash: None,
            approved_at: None,
            published_revision: None,
            published_at: None,
            created_at: THEN,
            updated_at: THEN,
        }
    }

    fn headline() -> headline::Model {
        headline::Model {
            id: Uuid::from_u128(4),
            workspace_id: Uuid::from_u128(2),
            project_id: Uuid::from_u128(3),
            headline: "Gift cards".to_owned(),
            slug: "gift-cards".to_owned(),
            text_key: "gift cards".to_owned(),
            brief: None,
            keyword: None,
            origin: HeadlineOrigin::Added,
            state: HeadlineState::Written,
            prioritized: false,
            scheduled_at: Some(THEN),
            decided_at: None,
            evidence_run_id: None,
            evidence_kind: None,
            evidence_keyword: None,
            volume: None,
            difficulty: None,
            intent: None,
            competitor: None,
            competitor_position: None,
            score: None,
            source_kind: None,
            source_url: None,
            source_title: None,
            source_publisher: None,
            source_published_at: None,
            source_run_id: None,
            created_at: THEN,
            updated_at: THEN,
        }
    }

    fn written(article: &article::Model, cover: Option<&Cover>, of: &headline::Model) -> Value {
        let data = StructuredArticle::of(article, cover, of);
        serde_json::to_value(data).expect("structured data")
    }

    #[test]
    fn an_article_says_only_what_it_has() {
        let expected = json!({
            "@context": "https://schema.org",
            "@type": "BlogPosting",
            "headline": "x".repeat(109),
            "description": "About gift cards.",
            "inLanguage": "en",
            "dateCreated": "2026-03-02T09:00:00.000Z",
            "dateModified": "2026-03-02T09:00:00.000Z",
            "wordCount": 3,
        });
        assert_eq!(written(&article(), None, &headline()), expected);
    }

    #[test]
    fn a_published_story_with_a_picture_says_who_to_credit() {
        let mut row = article();
        row.published_at = Some(THEN);
        row.sources = vec!["https://example.com/study".to_owned()];
        let mut story = headline();
        story.keyword = Some("gift cards".to_owned());
        story.source_kind = Some(SourceKind::News);
        let cover = json!({
            "source": "commons", "url": "https://images.example.com/chair.jpg", "width": 1200, "height": 800,
            "alt": "A salon chair", "page": "https://images.example.com/File:Chair.jpg", "title": "Chair.jpg",
            "license": "CC BY-SA 4.0", "licenseUrl": "https://licenses.example.com/by-sa", "creator": "Lena",
            "attributionRequired": true, "credit": "Photo: Lena, CC BY-SA 4.0",
        });
        let cover: Cover = serde_json::from_value(cover).expect("a cover");
        let data = written(&row, Some(&cover), &story);
        assert_eq!(data["@type"], "NewsArticle");
        assert_eq!(data["datePublished"], "2026-03-02T09:00:00.000Z");
        assert_eq!(data["keywords"], "gift cards");
        assert_eq!(data["citation"], json!(["https://example.com/study"]));
        let image = json!({
            "@type": "ImageObject", "url": "https://images.example.com/chair.jpg", "width": 1200, "height": 800,
            "creditText": "Photo: Lena, CC BY-SA 4.0",
            "acquireLicensePage": "https://images.example.com/File:Chair.jpg",
            "license": "https://licenses.example.com/by-sa",
        });
        assert_eq!(data["image"], image);
    }
}
