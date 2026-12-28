// SPDX-License-Identifier: Apache-2.0
//! What the module `content` tells others about the site of a project: an article went live, or came down.

use ever_pinler_core::name::EventType;
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

/// A person published a version of an article. It is sent in the transaction that publishes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArticlePublished {
    /// The project.
    pub project_id: ProjectId,
    /// The article.
    pub article_id: Uuid,
    /// The version sites show now.
    pub revision: i32,
    /// The slug of that version.
    #[schemars(extend("x-public" = "it stands in the address of a page everybody may read"))]
    pub slug: String,
    /// The address of the page, once the project said where its articles live.
    #[schemars(extend("x-public" = "the address of a page everybody may read"))]
    pub url: Option<String>,
    /// When it was published.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
}

impl Event for ArticlePublished {
    const TYPE: EventType = EventType::from_static("content.article.published.v1");
    const DESCRIPTION: &'static str = "A version of an article was published on the site.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        Some(self.article_id)
    }
}

/// A published article was taken off the site. It is sent in the transaction that takes it down.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArticleUnpublished {
    /// The project.
    pub project_id: ProjectId,
    /// The article.
    pub article_id: Uuid,
    /// The version sites showed until now.
    pub revision: i32,
    /// The slug of that version.
    #[schemars(extend("x-public" = "it stood in the address of a page everybody could read"))]
    pub slug: String,
    /// The address the page had, when the project said where its articles live.
    #[schemars(extend("x-public" = "the address of a page everybody could read"))]
    pub url: Option<String>,
    /// When it was taken down.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
}

impl Event for ArticleUnpublished {
    const TYPE: EventType = EventType::from_static("content.article.unpublished.v1");
    const DESCRIPTION: &'static str = "A published article was taken off the site.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        Some(self.article_id)
    }
}
