// SPDX-License-Identifier: Apache-2.0
//! Publishing an approved article, taking it down, and what the site of a project reads.

use axum::Json;
use axum::extract::State;
use ever_pinler_article_output::NofollowRule;
use ever_pinler_auth::SignedIn;
use ever_pinler_content_api::{ArticlePublished, ArticleUnpublished};
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_events::{AuditEntry, Door};
use ever_pinler_http::{ApiError, ApiResult, Body, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use uuid::Uuid;

use super::articles::{Found, answer, found, keep};
use super::{Opened, PAGES, open};
use crate::deliveries::{Happened, tell};
use crate::drafts::Draft;
use crate::headlines::Page;
use crate::publishing::{Wanted, publish, published, published_slug, take_down};
use crate::rendering::{NoHtml, html_of};
use crate::settings::find as find_settings;
use crate::site::{article_url, find as find_site};
use crate::submitting::not_saved;
use crate::tables::kinds::{ArticleEvent, ArticleState};
use crate::views::{
    ApproveInput, ArticleKind, ArticleView, PublishedFilter, PublishedSummaryView, PublishedView,
};
use crate::{ARTICLE_PUBLISHED, ARTICLE_TAKEN_DOWN};

fn tool(name: &'static str) -> ToolNote {
    ToolNote::new(ToolName::from_static(name)).rename(Member::path("id"), "projectId")
}

/// A decision about an article, which the person sees by its title, its address, its length and the code it carries.
fn decision(words: &str) -> Decision {
    Decision::new(words)
        .read_by(ToolName::from_static("get_content_article"))
        .shows("Title", "title")
        .shows("Address", "slug")
        .shows("Words", "wordCount")
        .shows("Mini-tool", "toolTitle")
        .shows("Characters of the mini-tool", "toolCharacters")
}

pub(super) fn publish_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    tool("publish_content_article")
        .description("Publish an approved article, passing the content hash of the version that was read. Sites then read it through list_published_content and every webhook of the project hears about it. Publishing puts the article on a live site, so ask the person first.")
        .hints(hints.open_world(true))
        .a_person_decides(
            decision("Publishes this version of the article. The site shows it from then on.")
                .version("contentHash"),
        )
}

pub(super) fn unpublish_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(true).idempotent(true);
    tool("unpublish_content_article")
        .description("Take a published article off the sites that read it. The article stays in the workspace and can be published again. Ask the person first.")
        .hints(hints.open_world(true))
        .body(ToolBody::EmptyObject)
        .a_person_decides(decision("Takes this article off the site. It stays in the workspace."))
}

pub(super) fn list_tool() -> ToolNote {
    tool("list_published_content")
        .description("List the published articles a site shows, newest first, each at its published revision. Each has a kind: news when it was written about a news story, video when it was written from a YouTube video, article otherwise. Pass kind to list only one of them.")
        .hints(ToolHints::reads())
        .differs("limit", PAGES)
        .differs("offset", PAGES)
}

pub(super) fn get_tool() -> ToolNote {
    tool("get_published_content")
        .description("Read a published article by its slug, with its Markdown, the same body as HTML and the structured data a page can embed.")
        .hints(ToolHints::reads())
        .differs("slug", "The operation answers a slug it does not know with the old sentence, so the tool no longer refuses one first.")
}

/// The refusal of an article that holds more than the server works on.
fn no_html(why: NoHtml) -> ApiError {
    match why {
        NoHtml::TooLong(_) => Problem::bad_request(why.to_string()).into(),
        NoHtml::Unfinished(_) => {
            let sentence = "The article could not be turned into HTML right now. Try again.";
            ApiError::from(Problem::unavailable("no_article_html", sentence)).log(why)
        }
    }
}

/// Publish the approved version that was read
///
/// The content hash must be the one of the approved version. Publishing the version that is live changes nothing. A
/// newer draft waits until it is approved and published too.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/content/articles/{articleId}/publish",
    operation_id = "publishContentArticle",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("articleId" = Uuid, Path, description = "The article."),
    ),
    request_body = ApproveInput,
    responses((status = 200, description = "Successful response.", body = ArticleView))
)]
pub(super) async fn publish_content_article(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, article)): Path<(Uuid, Uuid)>,
    Body(input): Body<ApproveInput>,
) -> ApiResult<Json<ArticleView>> {
    let Found { txn, project, row } = found(&cx, &caller, id, article).await?;
    if input.content_hash != row.content_hash {
        let sentence =
            "The article changed since you read it. Read it again and publish what you read.";
        return Err(Problem::conflict("article_changed", sentence).into());
    }
    if row.state != ArticleState::Approved {
        let sentence = "Approve this version before publishing it.";
        return Err(Problem::conflict("article_not_approved", sentence).into());
    }
    if row.published_revision == Some(row.revision) {
        return answer(txn, project.id, row).await;
    }
    txn.rollback().await?;
    // What no site could show is not published.
    html_of(&Draft::of_article(&row)?, None)
        .await
        .map_err(no_html)?;
    let txn = cx.txn(&TenantScope::of(&caller)).await?;
    let now = cx.now();
    let saved = publish(&txn, &row, now).await?.map_err(not_saved)?;
    let happened = Happened {
        article: saved.id,
        event: ArticleEvent::Published,
        revision: saved.revision,
    };
    tell(&cx, &txn, project.id, happened).await?;
    let site = find_site(&txn, project.id).await?;
    let event = ArticlePublished {
        project_id: project.id,
        article_id: saved.id,
        revision: saved.revision,
        url: article_url(site.as_ref(), &saved.slug),
        slug: saved.slug.clone(),
        at: now,
    };
    cx.events().emit(&txn, &event).await?;
    let entry = AuditEntry::by_caller(ARTICLE_PUBLISHED, &caller, Door::Api)
        .about(saved.id)
        .detail("revision", saved.revision);
    cx.audit().write(&txn, entry).await?;
    keep(txn, project.id, saved).await
}

/// Take a published article off the site
///
/// Sites stop reading it. The article and its versions stay, and it can be published again.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/content/articles/{articleId}/unpublish",
    operation_id = "unpublishContentArticle",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("articleId" = Uuid, Path, description = "The article."),
    ),
    responses((status = 200, description = "Successful response.", body = ArticleView))
)]
pub(super) async fn unpublish_content_article(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, article)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<ArticleView>> {
    let Found { txn, project, row } = found(&cx, &caller, id, article).await?;
    let slug = published_slug(&txn, &row).await?;
    let Some((slug, revision)) = slug.zip(row.published_revision) else {
        return answer(txn, project.id, row).await;
    };
    let now = cx.now();
    let saved = take_down(&txn, &row, now).await?.map_err(not_saved)?;
    let happened = Happened {
        article: saved.id,
        event: ArticleEvent::Unpublished,
        revision,
    };
    tell(&cx, &txn, project.id, happened).await?;
    let site = find_site(&txn, project.id).await?;
    let event = ArticleUnpublished {
        project_id: project.id,
        article_id: saved.id,
        revision,
        url: article_url(site.as_ref(), &slug),
        slug,
        at: now,
    };
    cx.events().emit(&txn, &event).await?;
    let entry = AuditEntry::by_caller(ARTICLE_TAKEN_DOWN, &caller, Door::Api)
        .about(saved.id)
        .detail("revision", revision);
    cx.audit().write(&txn, entry).await?;
    keep(txn, project.id, saved).await
}

/// List what is published
///
/// The latest published first, each at the version sites show, without its body.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/published",
    operation_id = "listPublishedContent",
    tag = "Content",
    params(("id" = Uuid, Path, description = "The project."), PublishedFilter, Paging),
    responses((status = 200, description = "Successful response.", body = Vec<PublishedSummaryView>))
)]
pub(super) async fn list_published_content(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(filter): Query<PublishedFilter>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<Vec<PublishedSummaryView>>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let page = Page {
        limit: paging.limit(),
        offset: paging.offset(),
    };
    let wanted = Wanted {
        slug: None,
        about: filter.kind.map(ArticleKind::about),
    };
    let rows = published(&txn, project.id, wanted, page).await?;
    let site = find_site(&txn, project.id).await?;
    txn.rollback().await?;
    let views = rows.into_iter().map(|row| {
        let url = article_url(site.as_ref(), &row.version.slug);
        PublishedSummaryView::of(&row, url)
    });
    let views: Result<Vec<_>, _> = views.collect();
    Ok(Json(views?))
}

/// Read a published article by its slug
///
/// The version sites show, with its Markdown, the same body as HTML and structured data a page can embed. Links out of
/// the site carry nofollow when the content settings ask for it.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/published/{slug}",
    operation_id = "getPublishedContent",
    tag = "Content",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("slug" = String, Path, min_length = 1, max_length = 100, description = "The slug of the published version."),
    ),
    responses((status = 200, description = "Successful response.", body = PublishedView))
)]
pub(super) async fn get_published_content(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, slug)): Path<(Uuid, String)>,
) -> ApiResult<Json<PublishedView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let wanted = Wanted {
        slug: Some(&slug),
        about: None,
    };
    let first = Page {
        limit: 1,
        offset: 0,
    };
    let rows = published(&txn, project.id, wanted, first).await?;
    let site = find_site(&txn, project.id).await?;
    let choices = find_settings(&txn, project.id).await?.choices;
    txn.rollback().await?;
    let found = rows.into_iter().next();
    let found = found.ok_or_else(|| Problem::not_found("No published article uses this slug."))?;
    let nofollow = NofollowRule::new(
        choices.nofollow_external_links,
        &project.domain,
        &choices.followed_domains,
    );
    let draft = Draft::of_version(&found.version)?;
    let html = html_of(&draft, nofollow).await.map_err(no_html)?;
    let url = article_url(site.as_ref(), &found.version.slug);
    Ok(Json(PublishedView::of(&found, draft, url, html)))
}
