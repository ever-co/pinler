// SPDX-License-Identifier: Apache-2.0
//! Articles as the operations take and answer them.

use ever_pinler_article_output::{Cover, Tool, tool_page};
use ever_pinler_db::DbErr;
use ever_pinler_text_rules::length::utf16_units;
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::OffsetDateTime;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::schema::{AdditionalProperties, Object, ObjectBuilder, Schema, Type};
use utoipa::openapi::{KnownFormat, RefOr, SchemaFormat};
use utoipa::{IntoParams, PartialSchema, ToSchema};
use uuid::Uuid;

use super::HeadlineView;
use super::tools::ToolWritingView;
use crate::checks::{
    Check, Checks, SHORT_ARTICLE_WORDS, SHOWN_META, SHOWN_TITLE, Severity, word_count,
};
use crate::drafts::{Draft, read};
use crate::structured::StructuredArticle;
use crate::tables::kinds::{ArticleOrigin, ArticleState};
use crate::tables::{article, headline, tool_job, version};

/// Who sends a version. Pinler's own writer and the page sets write theirs without this operation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ArticleSender, default = "manual")]
pub(crate) enum Sender {
    Agent,
    #[default]
    Manual,
}

impl From<Sender> for ArticleOrigin {
    fn from(sender: Sender) -> Self {
        match sender {
            Sender::Agent => Self::Agent,
            Sender::Manual => Self::Manual,
        }
    }
}

/// The article of a scheduled headline.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = ArticleDraftInput)]
pub(crate) struct DraftInput {
    /// Defaults to the headline.
    #[schema(nullable = false, min_length = 1, max_length = 160, extensions(("x-trim" = json!(true))))]
    pub(crate) title: Option<String>,
    /// Defaults to the headline's slug.
    #[schema(
        nullable = false,
        min_length = 1,
        max_length = 100,
        pattern = "^[a-z0-9]+(?:-[a-z0-9]+)*$",
        extensions(("x-message" = json!("Use lowercase letters, digits and single hyphens in the slug.")))
    )]
    pub(crate) slug: Option<String>,
    #[schema(max_length = 320, extensions(("x-trim" = json!(true))))]
    pub(crate) meta_description: String,
    /// The body in Markdown. The title is the page heading, so sections use ##.
    #[schema(min_length = 1, max_length = 200_000)]
    pub(crate) markdown: String,
    /// HTTP or HTTPS pages the article relies on. A figure needs its source linked in its paragraph or listed here.
    #[schema(nullable = false, max_items = 50)]
    pub(crate) sources: Option<Vec<SourceAddress>>,
    #[schema(nullable = false, inline)]
    pub(crate) origin: Option<Sender>,
}

/// The address of a page an article relies on. It becomes a link, so only an address of the web is one.
#[derive(Debug, Clone, Deserialize)]
#[serde(transparent)]
pub(crate) struct SourceAddress(pub(crate) String);

impl PartialSchema for SourceAddress {
    fn schema() -> RefOr<Schema> {
        let refusal = [(
            "x-message",
            json!("each value in sources must be a URL address"),
        )];
        ObjectBuilder::new()
            .schema_type(Type::String)
            .format(Some(SchemaFormat::KnownFormat(KnownFormat::Uri)))
            .max_length(Some(2048))
            .pattern(Some("^[Hh][Tt][Tt][Pp][Ss]?://"))
            .extensions(Some(Extensions::from_iter(refusal)))
            .into()
    }
}

impl ToSchema for SourceAddress {
    fn name() -> std::borrow::Cow<'static, str> {
        "ArticleSourceAddress".into()
    }
}

/// What changes about an article. A member left out keeps its value.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = ArticleUpdateInput)]
pub(crate) struct ArticleUpdate {
    /// The revision that was read.
    #[schema(minimum = 1)]
    pub(crate) revision: i32,
    #[schema(nullable = false, min_length = 1, max_length = 160, extensions(("x-trim" = json!(true))))]
    pub(crate) title: Option<String>,
    #[schema(
        nullable = false,
        min_length = 1,
        max_length = 100,
        pattern = "^[a-z0-9]+(?:-[a-z0-9]+)*$",
        extensions(("x-message" = json!("Use lowercase letters, digits and single hyphens in the slug.")))
    )]
    pub(crate) slug: Option<String>,
    #[schema(nullable = false, max_length = 320, extensions(("x-trim" = json!(true))))]
    pub(crate) meta_description: Option<String>,
    #[schema(nullable = false, min_length = 1, max_length = 200_000)]
    pub(crate) markdown: Option<String>,
    /// HTTP or HTTPS pages the article relies on. A figure needs its source linked in its paragraph or listed here.
    #[schema(nullable = false, max_items = 50)]
    pub(crate) sources: Option<Vec<SourceAddress>>,
    #[schema(nullable = false, inline)]
    pub(crate) origin: Option<Sender>,
}

/// Which version of an article comes back.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = RestoreArticleInput)]
pub(crate) struct RestoreInput {
    /// The version that comes back.
    #[schema(minimum = 1)]
    pub(crate) version: i32,
    /// The revision that was read.
    #[schema(minimum = 1)]
    pub(crate) revision: i32,
}

/// The approval of what somebody read.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = ApproveArticleInput)]
pub(crate) struct ApproveInput {
    /// The content hash of the version that was read.
    #[schema(pattern = "^[a-f0-9]{64}$")]
    pub(crate) content_hash: String,
}

fn states() -> Object {
    let unknown = [("x-message", json!("Unknown article state."))];
    ObjectBuilder::new()
        .schema_type(Type::String)
        .enum_values(Some(["draft", "approved"]))
        .extensions(Some(Extensions::from_iter(unknown)))
        .build()
}

/// Which articles somebody wants.
#[derive(Debug, Clone, Copy, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ArticleFilter {
    /// Only articles in this state.
    #[param(schema_with = states)]
    pub(crate) state: Option<ArticleState>,
}

/// An openly licensed image shown at the top of the article, with what its licence asks the site to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ArticleCover)]
pub(crate) struct CoverView {
    /// Where the image comes from.
    source: String,
    /// The image file, at most 1200 pixels wide.
    #[schema(format = Uri)]
    url: String,
    #[schema(minimum = 1)]
    width: u32,
    #[schema(minimum = 1)]
    height: u32,
    /// What the image shows, for people who cannot see it.
    alt: String,
    /// The file's page on its source, with its full licence terms.
    #[schema(format = Uri)]
    page: String,
    title: String,
    /// The licence's short name, such as CC BY-SA 4.0.
    license: String,
    #[schema(required = true, format = Uri)]
    license_url: Option<String>,
    #[schema(required = true)]
    creator: Option<String>,
    /// Whether the licence asks the site to show the credit.
    attribution_required: bool,
    /// A credit line to show with the image, such as Photo: Lena, CC BY-SA 4.0, via Wikimedia Commons.
    credit: String,
}

impl From<Cover> for CoverView {
    fn from(cover: Cover) -> Self {
        Self {
            source: cover.source,
            url: cover.url,
            width: cover.width,
            height: cover.height,
            alt: cover.alt,
            page: cover.page,
            title: cover.title,
            license: cover.license,
            license_url: cover.license_url,
            creator: cover.creator,
            attribution_required: cover.attribution_required,
            credit: cover.credit,
        }
    }
}

/// A mini-tool the published page shows after the opening paragraph, in a sandboxed frame with no network and no access
/// to the site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ArticleTool)]
pub(crate) struct ToolView {
    /// The frame's name, which screen readers read out.
    #[schema(max_length = 120)]
    title: String,
    /// What goes inside <body>: the tool's markup, styles and script.
    #[schema(max_length = 100_000)]
    html: String,
    /// The frame's height in pixels.
    #[schema(minimum = 120, maximum = 2000)]
    height: u32,
}

impl From<Tool> for ToolView {
    fn from(tool: Tool) -> Self {
        Self {
            title: tool.title,
            html: tool.html,
            height: tool.height,
        }
    }
}

/// An article without its body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContentArticleSummary)]
pub(crate) struct ArticleSummaryView {
    id: Uuid,
    project_id: Uuid,
    headline_id: Uuid,
    title: String,
    slug: String,
    meta_description: String,
    sources: Vec<String>,
    #[schema(required = true)]
    cover: Option<CoverView>,
    language: String,
    checks: Vec<Check>,
    state: ArticleState,
    origin: ArticleOrigin,
    #[schema(minimum = 1)]
    revision: i32,
    #[schema(pattern = "^[a-f0-9]{64}$")]
    content_hash: String,
    #[schema(required = true)]
    approved_hash: Option<String>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    approved_at: Option<OffsetDateTime>,
    /// The revision sites read. Later edits stay unpublished until the article is published again.
    #[schema(required = true, minimum = 1)]
    published_revision: Option<i32>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(required = true)]
    published_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment")]
    created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    updated_at: OffsetDateTime,
    /// The name of the article's mini-tool, if it has one.
    tool_title: Option<String>,
    word_count: usize,
    blocking: usize,
    warnings: usize,
}

impl ArticleSummaryView {
    pub(crate) fn of(row: article::Model) -> Result<Self, DbErr> {
        let cover: Option<Cover> = read(row.cover.as_ref())?;
        let tool: Option<Tool> = read(row.tool.as_ref())?;
        Self::with(row, cover, tool.map(|tool| tool.title))
    }

    fn with(
        row: article::Model,
        cover: Option<Cover>,
        tool_title: Option<String>,
    ) -> Result<Self, DbErr> {
        let checks: Checks = read(Some(&row.checks))?.unwrap_or_default();
        let blocking = checks.blocking().count();
        Ok(Self {
            word_count: word_count(&row.markdown),
            blocking,
            warnings: checks.0.len() - blocking,
            checks: checks.0,
            cover: cover.map(CoverView::from),
            tool_title,
            id: row.id,
            project_id: row.project_id,
            headline_id: row.headline_id,
            title: row.title,
            slug: row.slug,
            meta_description: row.meta_description,
            sources: row.sources,
            language: row.language,
            state: row.state,
            origin: row.origin,
            revision: row.revision,
            content_hash: row.content_hash,
            approved_hash: row.approved_hash,
            approved_at: row.approved_at,
            published_revision: row.published_revision,
            published_at: row.published_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

/// `BlogPosting` structured data a page can embed as it is, or `NewsArticle` for an article about a news story.
pub(super) fn structured_data() -> Object {
    let about = "BlogPosting structured data a page can embed as it is, or NewsArticle for an article about a news story.";
    ObjectBuilder::new()
        .schema_type(Type::Object)
        .description(Some(about))
        .additional_properties(Some(AdditionalProperties::<Schema>::FreeForm(true)))
        .build()
}

/// An article with its body.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContentArticle)]
pub(crate) struct ArticleView {
    #[serde(flatten)]
    summary: ArticleSummaryView,
    markdown: String,
    #[schema(required = true)]
    tool: Option<ToolView>,
    /// Who wrote the mini-tool, whoever changed the text around it since.
    #[schema(required = true)]
    tool_origin: Option<ArticleOrigin>,
    /// How many characters the mini-tool has.
    #[schema(required = true)]
    tool_characters: Option<usize>,
    /// The page the mini-tool runs in on the published site, with its policy of no network. Load it as the srcdoc of an
    /// iframe with sandbox="allow-scripts" to preview the tool; without that attribute the page stays empty. A site
    /// that allows only its own scripts loads the address of the page in its frame instead.
    #[schema(required = true)]
    tool_page: Option<String>,
    /// Pinler's last writing of the mini-tool, or null when it was never asked.
    #[schema(required = true)]
    tool_writing: Option<ToolWritingView>,
    #[schema(schema_with = structured_data)]
    json_ld: StructuredArticle,
    headline: HeadlineView,
}

/// What the versions and the attempts say about the mini-tool of an article.
#[derive(Debug, Clone, Default)]
pub(crate) struct AboutTool {
    pub(crate) origin: Option<ArticleOrigin>,
    pub(crate) writing: Option<tool_job::Model>,
}

impl ArticleView {
    pub(crate) fn of(
        row: article::Model,
        headline: headline::Model,
        about: AboutTool,
    ) -> Result<Self, DbErr> {
        let Draft {
            markdown,
            cover,
            tool,
            ..
        } = Draft::of_article(&row)?;
        let json_ld = StructuredArticle::of(&row, cover.as_ref(), &headline);
        let tool_title = tool.as_ref().map(|tool| tool.title.clone());
        Ok(Self {
            summary: ArticleSummaryView::with(row, cover, tool_title)?,
            markdown,
            tool_origin: about.origin,
            tool_characters: tool.as_ref().map(|tool| utf16_units(&tool.html)),
            tool_page: tool.as_ref().map(|tool| tool_page(&tool.html)),
            tool: tool.map(ToolView::from),
            tool_writing: about.writing.map(ToolWritingView::of).transpose()?,
            json_ld,
            headline: headline.into(),
        })
    }
}

impl ArticleView {
    /// The page of the mini-tool, unless a check of the tool is marked to fix: such a tool may send what is typed into
    /// it elsewhere, so it does not run in the workspace.
    pub(crate) fn running_tool(self) -> Option<String> {
        let mut found = self.summary.checks.iter();
        let is_held = found
            .any(|check| check.severity == Severity::Blocking && check.code.starts_with("tool-"));
        self.tool_page.filter(|_| !is_held)
    }
}

/// An article after a change.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ContentArticleChange)]
pub(crate) struct ArticleChangeView {
    #[serde(flatten)]
    pub(crate) article: ArticleView,
    /// The version before this change, which can be brought back. Null when nothing changed.
    #[schema(required = true, minimum = 1)]
    pub(crate) previous_revision: Option<i32>,
}

/// A saved version of an article without its body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ArticleVersionSummary)]
pub(crate) struct VersionSummaryView {
    id: Uuid,
    article_id: Uuid,
    #[schema(minimum = 1)]
    revision: i32,
    title: String,
    slug: String,
    meta_description: String,
    sources: Vec<String>,
    #[schema(required = true)]
    cover: Option<CoverView>,
    origin: ArticleOrigin,
    #[schema(pattern = "^[a-f0-9]{64}$")]
    content_hash: String,
    #[serde(with = "ever_pinler_core::moment")]
    created_at: OffsetDateTime,
    /// The name of the article's mini-tool, if it has one.
    tool_title: Option<String>,
    word_count: usize,
}

/// A saved version of an article.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ArticleVersion)]
pub(crate) struct VersionView {
    #[serde(flatten)]
    pub(crate) summary: VersionSummaryView,
    markdown: String,
    #[schema(required = true)]
    tool: Option<ToolView>,
}

impl VersionView {
    pub(crate) fn of(row: version::Model) -> Result<Self, DbErr> {
        let draft = Draft::of_version(&row)?;
        let summary = VersionSummaryView {
            id: row.id,
            article_id: row.article_id,
            revision: row.revision,
            title: draft.title,
            slug: draft.slug,
            meta_description: draft.meta_description,
            sources: draft.sources,
            cover: draft.cover.map(CoverView::from),
            origin: row.origin,
            content_hash: row.content_hash,
            created_at: row.created_at,
            tool_title: draft.tool.as_ref().map(|tool| tool.title.clone()),
            word_count: word_count(&draft.markdown),
        };
        Ok(Self {
            summary,
            markdown: draft.markdown,
            tool: draft.tool.map(ToolView::from),
        })
    }
}

/// The project of a brief.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = BriefProject)]
pub(crate) struct BriefProjectView {
    pub(crate) name: String,
    pub(crate) domain: String,
    pub(crate) market: String,
}

/// The lengths a page of results shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = BriefRange)]
pub(crate) struct RangeView {
    min: usize,
    max: usize,
}

/// The lengths the draft is checked against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = BriefRules)]
pub(crate) struct RulesView {
    title_shown_length: usize,
    meta_description: RangeView,
    short_article_words: usize,
}

impl Default for RulesView {
    fn default() -> Self {
        let (min, max) = SHOWN_META;
        Self {
            title_shown_length: SHOWN_TITLE,
            meta_description: RangeView { min, max },
            short_article_words: SHORT_ARTICLE_WORDS,
        }
    }
}

/// A page of the site an article can link to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = InternalLink)]
pub(crate) struct InternalLinkView {
    #[schema(format = Uri)]
    pub(crate) url: String,
    #[schema(required = true)]
    pub(crate) title: Option<String>,
}

/// The article a headline has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = BriefArticle)]
pub(crate) struct BriefArticleView {
    pub(crate) id: Uuid,
    #[schema(minimum = 1)]
    pub(crate) revision: i32,
    pub(crate) state: ArticleState,
    #[schema(pattern = "^[a-f0-9]{64}$")]
    pub(crate) content_hash: String,
}

/// What an article for a headline must follow.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ArticleBrief)]
pub(crate) struct BriefView {
    pub(crate) headline: HeadlineView,
    pub(crate) project: BriefProjectView,
    pub(crate) language: String,
    pub(crate) audience: String,
    pub(crate) cover: Vec<String>,
    pub(crate) avoid: Vec<String>,
    pub(crate) excluded_competitors: Vec<String>,
    pub(crate) rules: RulesView,
    pub(crate) instructions: Vec<String>,
    /// Pages of the site the article can link to, ranked for this headline.
    pub(crate) internal_links: Vec<InternalLinkView>,
    #[schema(required = true)]
    pub(crate) article: Option<BriefArticleView>,
}
