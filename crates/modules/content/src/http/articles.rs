// SPDX-License-Identifier: Apache-2.0
//! The articles of a project: what a writer is told, the versions somebody saves, and the approval of what was read.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::{ApiResult, Body, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use ever_pinler_projects_api::{Project, ProjectId};
use time::OffsetDateTime;
use uuid::Uuid;

use super::headlines::change_of_headline;
use super::{Opened, PAGES, REVISION, open};
use crate::articles::{
    NextVersion, approval_of, decide, find, list, of_headline, origin_of_tool, save, version,
    versions,
};
use crate::brief::instructions;
use crate::checks::Checks;
use crate::drafts::Draft;
use crate::headlines::{Page, find as find_headline};
use crate::settings::find as find_settings;
use crate::submitting::{Submission, checks_of, not_saved, submit};
use crate::tables::kinds::ArticleOrigin;
use crate::tables::{article, headline};
use crate::tool_attempts::latest;
use crate::views::{
    AboutTool, ApproveInput, ArticleChangeView, ArticleFilter, ArticleSummaryView, ArticleUpdate,
    ArticleView, BriefArticleView, BriefProjectView, BriefView, DraftInput, RestoreInput,
    RulesView, VersionSummaryView, VersionView,
};

const RESTORE: ToolName = ToolName::from_static("restore_content_article_version");

fn tool(name: &'static str) -> ToolNote {
    ToolNote::new(ToolName::from_static(name)).rename(Member::path("id"), "projectId")
}

/// A change inside Pinler that keeps every version before it.
fn changes() -> ToolHints {
    ToolHints::writes().destructive(false).open_world(false)
}

/// A change of an article, with the title the person knows it by.
pub(super) fn change_of_article(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_content_article"))
        .shows("Title until now", "title")
}

/// Brings back the version before a change, while the version the change made is still the current one.
pub(super) fn version_before() -> Undo {
    Undo::by(RESTORE)
        .answer("version", "previousRevision")
        .answer("revision", "revision")
}

pub(super) fn brief_tool() -> ToolNote {
    tool("get_article_brief")
        .description("Read everything an article for a headline must follow before writing it: the query and its evidence, the audience, what to cover and avoid, the competitors never to name, the meta description length and plain instructions.")
        .hints(ToolHints::reads())
}

pub(super) fn submit_tool() -> ToolNote {
    tool("submit_article_draft")
        .changes(change_of_headline("Keeps this article as the draft for the headline."))
        .description("Hand Pinler the article you wrote for a scheduled headline, in Markdown with the title as the page heading and ## sections. Pinler stores it as a draft, runs its checks and marks the headline written. Show the checks to the person; blocking ones must be fixed before approval.")
        .hints(changes().idempotent(false))
        .constant(Member::body("origin"), "agent")
        .trim(&["title", "metaDescription"])
}

pub(super) fn list_tool() -> ToolNote {
    tool("list_content_articles")
        .description("List the articles, latest change first, with how many blocking checks and warnings each has.")
        .hints(ToolHints::reads())
        .differs("limit", PAGES)
        .differs("offset", PAGES)
}

pub(super) fn get_tool() -> ToolNote {
    tool("get_content_article")
        .description("Read an article with its Markdown body, its checks, its content hash and its structured data. toolWriting says where Pinler's writing of its mini-tool stands.")
        .hints(ToolHints::reads())
}

pub(super) fn update_tool() -> ToolNote {
    tool("update_content_article")
        .changes(change_of_article(
            "Saves a new version of this article, which waits for a new approval.",
        ))
        .undone_by(version_before())
        .description("Save a new version of an article. Give the revision you read; fields left out keep their value. A change runs the checks again and returns the article to draft, so the person approves it again.")
        .hints(changes().idempotent(true))
        .constant(Member::body("origin"), "agent")
        .trim(&["title", "metaDescription"])
        .differs("revision", REVISION)
}

pub(super) fn versions_tool() -> ToolNote {
    tool("list_content_article_versions")
        .description(
            "List the saved versions of an article, newest first, with who wrote each one.",
        )
        .hints(ToolHints::reads())
        .differs("limit", PAGES)
        .differs("offset", PAGES)
}

pub(super) fn version_tool() -> ToolNote {
    tool("get_content_article_version")
        .description("Read one saved version of an article with its body.")
        .hints(ToolHints::reads())
        .differs("revision", "The operation answers a version the article does not have with the old sentence, so the tool no longer refuses one first.")
}

pub(super) fn restore_tool() -> ToolNote {
    let words = "Brings an earlier version of this article back as its newest one.";
    let change = change_of_article(words).shows("Version until now", "revision");
    ToolNote::new(RESTORE)
        .rename(Member::path("id"), "projectId")
        .changes(change.shows("Version that comes back", "input.version"))
        .undone_by(version_before())
        .description("Bring an earlier version of an article back as its newest version, with its title, slug, meta description, body, sources, cover and mini-tool. Give the revision you read. Every version stays. The checks run again, and the person approves the article again unless they approved exactly this text before.")
        .hints(changes().idempotent(true))
}

pub(super) fn approve_tool() -> ToolNote {
    tool("approve_content_article")
        .description("Approve an article only after the person has read it and said yes. Send the content hash of the version they read. A blocking check or a newer version refuses the approval with the reason.")
        .hints(changes().idempotent(true))
        .a_person_decides(
            Decision::new("Approves this version of the article. Nothing is published by it.")
                .read_by(ToolName::from_static("get_content_article"))
                .shows("Title", "title")
                .shows("Address", "slug")
                .shows("Words", "wordCount")
                .shows("Mini-tool", "toolTitle")
                .shows("Characters of the mini-tool", "toolCharacters")
                .shows("Warnings", "warnings")
                .version("contentHash"),
        )
}

/// Read what an article for this headline must follow
///
/// The headline, its query and evidence, the content settings, the rules the draft is checked against and plain
/// instructions a person or an agent can write from. When the headline already has an article its id, revision and
/// content hash come too.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/headlines/{headlineId}/brief",
    operation_id = "getArticleBrief",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("headlineId" = Uuid, Path, description = "The headline."),
    ),
    responses((status = 200, description = "Successful response.", body = BriefView))
)]
pub(super) async fn get_article_brief(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, headline)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<BriefView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let settings = find_settings(&txn, project.id).await?;
    let headline = headline_of(&txn, project.id, headline).await?;
    let article = of_headline(&txn, project.id, headline.id).await?;
    txn.rollback().await?;
    let choices = settings.choices;
    let language = choices.language.clone().unwrap_or(project.language);
    let article = article.map(|article| BriefArticleView {
        id: article.id,
        revision: article.revision,
        state: article.state,
        content_hash: article.content_hash,
    });
    Ok(Json(BriefView {
        instructions: instructions(&choices, &language, &headline, false),
        headline: headline.into(),
        project: BriefProjectView {
            name: project.name,
            domain: project.domain,
            market: project.market,
        },
        language,
        audience: choices.audience,
        cover: choices.cover,
        avoid: choices.avoid,
        excluded_competitors: choices.excluded_competitors,
        rules: RulesView::default(),
        internal_links: Vec::new(),
        article,
    }))
}

/// Submit the article for a scheduled headline
///
/// Stores the first version of the article, runs the checks and marks the headline written. The title and slug default to
/// the headline's. A headline that is not scheduled, or that already has an article, is refused; edit the article
/// instead.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/content/headlines/{headlineId}/article",
    operation_id = "submitArticleDraft",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("headlineId" = Uuid, Path, description = "The headline."),
    ),
    request_body = DraftInput,
    responses((status = 201, description = "The stored article with its checks.", body = ArticleView))
)]
pub(super) async fn submit_article_draft(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, headline)): Path<(Uuid, Uuid)>,
    Body(input): Body<DraftInput>,
) -> ApiResult<(StatusCode, Json<ArticleView>)> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let settings = find_settings(&txn, project.id).await?;
    let headline = headline_of(&txn, project.id, headline).await?;
    let sources = input.sources.unwrap_or_default().into_iter();
    let draft = Draft {
        title: input.title.unwrap_or_else(|| headline.headline.clone()),
        slug: input.slug.unwrap_or_else(|| headline.slug.clone()),
        meta_description: input.meta_description,
        markdown: input.markdown,
        sources: sources.map(|source| source.0).collect(),
        cover: None,
        tool: None,
    };
    let submission = Submission {
        project: &project,
        settings: &settings,
        headline: &headline,
        draft,
        origin: input.origin.unwrap_or_default().into(),
    };
    let submitted = submit(&txn, submission, cx.ids(), cx.now()).await??;
    txn.commit().await?;
    let view = ArticleView::of(submitted.article, submitted.headline, AboutTool::default())?;
    Ok((StatusCode::CREATED, Json(view)))
}

/// List articles
///
/// Most recently changed first, without the body. Each item counts its blocking checks and warnings.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/articles",
    operation_id = "listContentArticles",
    tag = "Content",
    params(("id" = Uuid, Path, description = "The project."), ArticleFilter, Paging),
    responses((status = 200, description = "Successful response.", body = Vec<ArticleSummaryView>))
)]
pub(super) async fn list_content_articles(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(filter): Query<ArticleFilter>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<Vec<ArticleSummaryView>>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let page = Page {
        limit: paging.limit(),
        offset: paging.offset(),
    };
    let rows = list(&txn, project.id, filter.state, page).await?;
    txn.rollback().await?;
    let views = rows.into_iter().map(ArticleSummaryView::of);
    let views: Result<Vec<_>, DbErr> = views.collect();
    Ok(Json(views?))
}

/// Read an article with its body, checks and structured data
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/articles/{articleId}",
    operation_id = "getContentArticle",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("articleId" = Uuid, Path, description = "The article."),
    ),
    responses((status = 200, description = "Successful response.", body = ArticleView))
)]
pub(super) async fn get_content_article(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, article)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<ArticleView>> {
    let Found { txn, row, project } = found(&cx, &caller, id, article).await?;
    answer(txn, project.id, row).await
}

/// Save a new version of an article
///
/// Fields left out keep their value. The revision sent must be the current one. A change creates a new version, runs the
/// checks again and returns the article to draft, so it needs a new approval. Sending the same content changes nothing.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/content/articles/{articleId}",
    operation_id = "updateContentArticle",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("articleId" = Uuid, Path, description = "The article."),
    ),
    request_body = ArticleUpdate,
    responses((status = 200, description = "Successful response.", body = ArticleChangeView))
)]
pub(super) async fn update_content_article(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, article)): Path<(Uuid, Uuid)>,
    Body(input): Body<ArticleUpdate>,
) -> ApiResult<Json<ArticleChangeView>> {
    let Found { txn, project, row } = found(&cx, &caller, id, article).await?;
    read_as(&row, input.revision)?;
    let mut draft = Draft::of_article(&row)?;
    if let Some(title) = input.title {
        draft.title = title;
    }
    if let Some(slug) = input.slug {
        draft.slug = slug;
    }
    if let Some(meta) = input.meta_description {
        draft.meta_description = meta;
    }
    if let Some(markdown) = input.markdown {
        draft.markdown = markdown;
    }
    if let Some(sources) = input.sources {
        draft.sources = sources.into_iter().map(|source| source.0).collect();
    }
    let origin = input.origin.unwrap_or_default().into();
    save_as(&cx, Found { txn, project, row }, draft, origin).await
}

/// Bring an earlier version of an article back
///
/// Its title, slug, meta description, body, sources, cover and mini-tool become the newest version, and every version
/// stays. The revision sent must be the current one. The checks run again. The version needs a new approval, unless a
/// person approved exactly this text before and no check is marked to fix. Bringing back what the article says already
/// changes nothing.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/content/articles/{articleId}/restore",
    operation_id = "restoreContentArticleVersion",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("articleId" = Uuid, Path, description = "The article."),
    ),
    request_body = RestoreInput,
    responses((status = 200, description = "Successful response.", body = ArticleChangeView))
)]
pub(super) async fn restore_content_article_version(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, article)): Path<(Uuid, Uuid)>,
    Body(input): Body<RestoreInput>,
) -> ApiResult<Json<ArticleChangeView>> {
    let found = found(&cx, &caller, id, article).await?;
    read_as(&found.row, input.revision)?;
    let earlier = version(&found.txn, found.row.id, input.version).await?;
    let earlier = earlier.ok_or_else(|| Problem::not_found("Version was not found."))?;
    let approved_at = approval_of(&found.txn, found.row.id, &earlier.content_hash).await?;
    let next = Next {
        draft: Draft::of_version(&earlier)?,
        origin: earlier.origin,
        approved_at,
    };
    save_next(&cx, found, next).await
}

/// List the saved versions of an article
///
/// Newest revision first, without the body.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/articles/{articleId}/versions",
    operation_id = "listContentArticleVersions",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("articleId" = Uuid, Path, description = "The article."),
        Paging,
    ),
    responses((status = 200, description = "Successful response.", body = Vec<VersionSummaryView>))
)]
pub(super) async fn list_content_article_versions(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, article)): Path<(Uuid, Uuid)>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<Vec<VersionSummaryView>>> {
    let Found { txn, row, .. } = found(&cx, &caller, id, article).await?;
    let page = Page {
        limit: paging.limit(),
        offset: paging.offset(),
    };
    let rows = versions(&txn, row.id, page).await?;
    txn.rollback().await?;
    let views = rows.into_iter().map(VersionView::of);
    let views = views.map(|view| view.map(|view| view.summary));
    let views: Result<Vec<_>, DbErr> = views.collect();
    Ok(Json(views?))
}

/// Read one saved version of an article
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/articles/{articleId}/versions/{revision}",
    operation_id = "getContentArticleVersion",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("articleId" = Uuid, Path, description = "The article."),
        ("revision" = i32, Path, description = "The version."),
    ),
    responses((status = 200, description = "Successful response.", body = VersionView))
)]
pub(super) async fn get_content_article_version(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, article, revision)): Path<(Uuid, Uuid, i32)>,
) -> ApiResult<Json<VersionView>> {
    let Found { txn, row, .. } = found(&cx, &caller, id, article).await?;
    let found = version(&txn, row.id, revision).await?;
    txn.rollback().await?;
    let found = found.ok_or_else(|| Problem::not_found("Version was not found."))?;
    Ok(Json(VersionView::of(found)?))
}

/// Approve the article content that was read
///
/// The content hash must match the current version. The checks run again against today's settings first, and any blocking
/// check refuses the approval with its reason. Approving the approved content again changes nothing.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/content/articles/{articleId}/approve",
    operation_id = "approveContentArticle",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("articleId" = Uuid, Path, description = "The article."),
    ),
    request_body = ApproveInput,
    responses((status = 200, description = "Successful response.", body = ArticleView))
)]
pub(super) async fn approve_content_article(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, article)): Path<(Uuid, Uuid)>,
    Body(input): Body<ApproveInput>,
) -> ApiResult<Json<ArticleView>> {
    let Found { txn, project, row } = found(&cx, &caller, id, article).await?;
    if row.approved_hash.as_ref() == Some(&input.content_hash) {
        return answer(txn, project.id, row).await;
    }
    if input.content_hash != row.content_hash {
        let sentence =
            "The article changed since you read it. Read it again and approve what you read.";
        return Err(Problem::conflict("article_changed", sentence).into());
    }
    let draft = Draft::of_article(&row)?;
    let checks = checks_today(&txn, project.id, &row, &draft).await?;
    let saved = decide(&txn, &row, &checks, cx.now()).await?;
    let saved = saved.map_err(not_saved)?;
    let holds: Vec<&str> = checks
        .blocking()
        .map(|check| check.message.as_str())
        .collect();
    if holds.is_empty() {
        return keep(txn, project.id, saved).await;
    }
    // What the checks found stays on the article, so the page shows why.
    txn.commit().await?;
    let sentence = format!("Fix these first: {}", holds.join(" "));
    Err(Problem::conflict("article_held", sentence).into())
}

/// An article of the caller, with the transaction it was read in.
pub(super) struct Found {
    pub(super) txn: TenantTxn,
    pub(super) project: Project,
    pub(super) row: article::Model,
}

pub(super) async fn found(
    cx: &ModuleContext,
    caller: &Principal,
    id: Uuid,
    article: Uuid,
) -> ApiResult<Found> {
    let Opened { txn, project } = open(cx, caller, id).await?;
    let row = find(&txn, project.id, article).await?;
    let row = row.ok_or_else(|| Problem::not_found("Article was not found."))?;
    Ok(Found { txn, project, row })
}

async fn headline_of(txn: &TenantTxn, project: ProjectId, id: Uuid) -> ApiResult<headline::Model> {
    let row = find_headline(txn, project, id).await?;
    let row = row.ok_or_else(|| Problem::not_found("Headline was not found."))?;
    Ok(row)
}

/// Refuses a change of an article that is not at the revision somebody read.
pub(super) fn read_as(row: &article::Model, revision: i32) -> Result<(), Problem> {
    if revision == row.revision {
        return Ok(());
    }
    let sentence = format!("The article changed since revision {revision}. Read it again.");
    Err(Problem::conflict("article_changed", sentence))
}

/// What an article says next.
struct Next {
    draft: Draft,
    origin: ArticleOrigin,
    /// When a person approved exactly this text before.
    approved_at: Option<OffsetDateTime>,
}

/// Keeps a new version of an article, which waits for an approval. The same content changes nothing.
pub(super) async fn save_as(
    cx: &ModuleContext,
    found: Found,
    draft: Draft,
    origin: ArticleOrigin,
) -> ApiResult<Json<ArticleChangeView>> {
    let next = Next {
        draft,
        origin,
        approved_at: None,
    };
    save_next(cx, found, next).await
}

/// Keeps a new version of an article with its checks of today. An approval of before counts only while no check holds
/// the text.
async fn save_next(
    cx: &ModuleContext,
    Found { txn, project, row }: Found,
    next: Next,
) -> ApiResult<Json<ArticleChangeView>> {
    if next.draft.hash() == row.content_hash {
        let Json(article) = answer(txn, project.id, row).await?;
        return Ok(Json(ArticleChangeView {
            article,
            previous_revision: None,
        }));
    }
    let checks = checks_today(&txn, project.id, &row, &next.draft).await?;
    let is_held = checks.blocking().next().is_some();
    let next = NextVersion {
        version: cx.ids().next(),
        draft: next.draft,
        checks,
        origin: next.origin,
        approved_at: next.approved_at.filter(|_| !is_held),
    };
    let saved = save(&txn, &row, next, cx.now()).await?.map_err(not_saved)?;
    let Json(article) = keep(txn, project.id, saved).await?;
    Ok(Json(ArticleChangeView {
        article,
        previous_revision: Some(row.revision),
    }))
}

/// Answers an article as it stands.
pub(super) async fn answer(
    txn: TenantTxn,
    project: ProjectId,
    row: article::Model,
) -> ApiResult<Json<ArticleView>> {
    let view = view_of(&txn, project, row).await?;
    txn.rollback().await?;
    Ok(Json(view))
}

/// Keeps a change and answers the article.
pub(super) async fn keep(
    txn: TenantTxn,
    project: ProjectId,
    row: article::Model,
) -> ApiResult<Json<ArticleView>> {
    let view = view_of(&txn, project, row).await?;
    txn.commit().await?;
    Ok(Json(view))
}

async fn view_of(
    txn: &TenantTxn,
    project: ProjectId,
    row: article::Model,
) -> ApiResult<ArticleView> {
    let headline = headline_of(txn, project, row.headline_id).await?;
    let about = AboutTool {
        origin: origin_of_tool(txn, &row).await?,
        writing: latest(txn, row.id).await?,
    };
    Ok(ArticleView::of(row, headline, about)?)
}

/// The checks of a version of a stored article against today's settings.
async fn checks_today(
    txn: &TenantTxn,
    project: ProjectId,
    row: &article::Model,
    draft: &Draft,
) -> ApiResult<Checks> {
    let settings = find_settings(txn, project).await?;
    let headline = headline_of(txn, project, row.headline_id).await?;
    Ok(checks_of(draft, &settings.choices, &headline))
}
