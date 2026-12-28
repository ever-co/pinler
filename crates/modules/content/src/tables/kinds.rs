// SPDX-License-Identifier: Apache-2.0
//! The closed lists of values the tables keep, each as its text in the database.

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// The period a pace counts in.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    EnumIter,
    DeriveActiveEnum,
    Serialize,
    Deserialize,
    ToSchema,
)]
#[sea_orm(rs_type = "String", db_type = "Text")]
#[serde(rename_all = "snake_case")]
#[schema(as = ContentPeriod)]
pub(crate) enum Period {
    #[sea_orm(string_value = "day")]
    Day,
    #[default]
    #[sea_orm(string_value = "week")]
    Week,
    #[sea_orm(string_value = "month")]
    Month,
}

/// Where a headline stands.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    Serialize,
    Deserialize,
    ToSchema,
)]
#[sea_orm(rs_type = "String", db_type = "Text")]
#[serde(rename_all = "snake_case")]
#[schema(as = HeadlineState)]
pub(crate) enum HeadlineState {
    /// Proposed from research, waiting for a decision.
    #[sea_orm(string_value = "suggested")]
    Suggested,
    /// In the writing queue.
    #[sea_orm(string_value = "scheduled")]
    Scheduled,
    /// Taken out of the plan. Its wording, slug and story are free again.
    #[sea_orm(string_value = "declined")]
    Declined,
    /// Its article is being written.
    #[sea_orm(string_value = "writing")]
    Writing,
    /// Its article is there.
    #[sea_orm(string_value = "written")]
    Written,
}

impl HeadlineState {
    /// The state as the API writes it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Suggested => "suggested",
            Self::Scheduled => "scheduled",
            Self::Declined => "declined",
            Self::Writing => "writing",
            Self::Written => "written",
        }
    }
}

/// Who proposed a headline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, ToSchema)]
#[sea_orm(rs_type = "String", db_type = "Text")]
#[serde(rename_all = "snake_case")]
#[schema(as = HeadlineOrigin)]
pub(crate) enum HeadlineOrigin {
    /// Pinler, from research.
    #[sea_orm(string_value = "suggested")]
    Suggested,
    /// A person or an agent.
    #[sea_orm(string_value = "added")]
    Added,
}

/// What a headline with a source reports on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, ToSchema)]
#[sea_orm(rs_type = "String", db_type = "Text")]
#[serde(rename_all = "snake_case")]
#[schema(as = HeadlineSourceKind)]
pub(crate) enum SourceKind {
    #[sea_orm(string_value = "news")]
    News,
    #[sea_orm(string_value = "video")]
    Video,
}

/// Whether a person approved an article as it stands.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize, ToSchema,
)]
#[sea_orm(rs_type = "String", db_type = "Text")]
#[serde(rename_all = "snake_case")]
#[schema(as = ArticleState)]
pub(crate) enum ArticleState {
    #[sea_orm(string_value = "draft")]
    Draft,
    #[sea_orm(string_value = "approved")]
    Approved,
}

/// Who wrote this version: an agent, a person, Pinler's writer, or a page set's templates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, ToSchema)]
#[sea_orm(rs_type = "String", db_type = "Text")]
#[serde(rename_all = "snake_case")]
#[schema(as = ArticleOrigin)]
pub(crate) enum ArticleOrigin {
    #[sea_orm(string_value = "agent")]
    Agent,
    #[sea_orm(string_value = "manual")]
    Manual,
    #[sea_orm(string_value = "pinler")]
    Pinler,
    #[sea_orm(string_value = "template")]
    Template,
}

/// How far an attempt of Pinler to write something is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, ToSchema)]
#[sea_orm(rs_type = "String", db_type = "Text")]
#[serde(rename_all = "snake_case")]
#[schema(as = WritingJobState)]
pub(crate) enum AttemptState {
    #[sea_orm(string_value = "queued")]
    Queued,
    #[sea_orm(string_value = "running")]
    Running,
    #[sea_orm(string_value = "done")]
    Done,
    #[sea_orm(string_value = "failed")]
    Failed,
}

/// What happened to an article, as a site hears it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, ToSchema)]
#[sea_orm(rs_type = "String", db_type = "Text")]
#[schema(as = ContentEvent)]
pub(crate) enum ArticleEvent {
    #[sea_orm(string_value = "article.published")]
    #[serde(rename = "article.published")]
    Published,
    #[sea_orm(string_value = "article.unpublished")]
    #[serde(rename = "article.unpublished")]
    Unpublished,
}

impl ArticleEvent {
    /// Its name in the header of a delivery.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Published => "article.published",
            Self::Unpublished => "article.unpublished",
        }
    }
}

/// How far an event is on its way to a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, ToSchema)]
#[sea_orm(rs_type = "String", db_type = "Text")]
#[serde(rename_all = "snake_case")]
#[schema(as = ContentDeliveryState)]
pub(crate) enum SendState {
    #[sea_orm(string_value = "queued")]
    Queued,
    #[sea_orm(string_value = "sending")]
    Sending,
    #[sea_orm(string_value = "delivered")]
    Delivered,
    #[sea_orm(string_value = "failed")]
    Failed,
}
