// SPDX-License-Identifier: Apache-2.0
//! The journalists who write about a topic: the authors of news articles a person or an agent found, most often with the
//! news search job of the tools in the customer's own key. Each article's own page is read for its byline. Pinler keeps
//! nothing of it and reads no email address or phone number: a journalist is written to through the outlet's own pages.

use std::cmp::Reverse;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_destinations::compare_names;
use ever_pinler_destinations::handoff::site_host;
use ever_pinler_destinations::listing::PageState;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_text_rules::characters::trim;
use futures_util::{StreamExt as _, stream};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa::openapi::Object;
use uuid::Uuid;

use super::{Opened, open};
use crate::read::byline::{Byline, byline};
use crate::read::pages;
use crate::views::words;

/// The most articles one call reads.
const MOST_ARTICLES: usize = 20;
/// The articles read at the same time.
const READ_AT_ONCE: usize = 4;
const NOT_PAGES: &str = "Give each article as an https address.";
const NONE_GIVEN: &str = "Give at least one article.";
const TOO_MANY: &str = "Give at most 20 articles at once.";

pub(crate) fn find_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("find_journalists"))
        .description("Find the journalists who wrote news articles, from each article's own page: the author's name and author page on the same site, with the articles each wrote, the one with the most articles first. Give up to 20 article addresses, such as the results of the news search job of the tools (`search.news`) on the topic of a press release. Reads public pages only, keeps nothing, and reads no email address or phone number: a person contacts a journalist through the outlet's own pages.")
        .hints(ToolHints::reads().open_world(true))
        .rename(Member::path("id"), "projectId")
}

/// The articles to read.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = JournalistsInput)]
pub(crate) struct ArticlesInput {
    /// The https addresses of news articles, 20 at most.
    #[schema(min_items = 1, max_items = 20)]
    urls: Vec<String>,
}

/// An article a journalist wrote.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = JournalistArticle)]
pub(crate) struct ArticleView {
    url: String,
    /// The headline the page gives itself.
    #[schema(required = true)]
    headline: Option<String>,
    /// The publication date the page gives, as it writes it.
    #[schema(required = true)]
    published_at: Option<String>,
}

/// A journalist and the articles of theirs that were read.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Journalist)]
pub(crate) struct JournalistView {
    name: String,
    /// The host of the outlet, without www.
    site: String,
    /// The author's page on the outlet's own site.
    #[schema(required = true)]
    author_url: Option<String>,
    articles: Vec<ArticleView>,
}

fn unread_reasons() -> Object {
    words(&["gone", "unreadable", "no-author"])
}

/// An article that named no journalist.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = UnreadArticle)]
pub(crate) struct UnreadView {
    url: String,
    /// gone: the page is gone; unreadable: the site did not let it be read; no-author: it names no person as its author.
    #[schema(schema_with = unread_reasons)]
    reason: String,
}

/// The journalists of the articles, and the articles that named none.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Journalists)]
pub(crate) struct JournalistsView {
    /// The journalist with the most articles first, then by name.
    journalists: Vec<JournalistView>,
    unread: Vec<UnreadView>,
}

/// The addresses to read, each once, or why they cannot be read.
fn articles(input: ArticlesInput) -> Result<Vec<String>, Problem> {
    let mut urls: Vec<String> = Vec::new();
    for url in input.urls {
        let url = trim(&url).to_owned();
        if site_host(&url).is_none() {
            return Err(Problem::bad_request(NOT_PAGES));
        }
        if !urls.contains(&url) {
            urls.push(url);
        }
    }
    if urls.is_empty() {
        return Err(Problem::bad_request(NONE_GIVEN));
    }
    if urls.len() > MOST_ARTICLES {
        return Err(Problem::bad_request(TOO_MANY));
    }
    Ok(urls)
}

/// What one article's page gave.
enum Read {
    Written(Byline),
    Unread(&'static str),
}

async fn read(outbound: &dyn Outbound, url: &str) -> Read {
    let page = pages::document(outbound, url, url).await;
    match page.state {
        PageState::Found => Read::Written(byline(&page.body, &page.url)),
        PageState::Gone => Read::Unread("gone"),
        PageState::Unreadable => Read::Unread("unreadable"),
    }
}

/// The journalists of the articles read, each name once per outlet.
fn gathered(read: Vec<(String, Read)>) -> JournalistsView {
    let mut journalists: Vec<JournalistView> = Vec::new();
    let mut unread = Vec::new();
    for (url, found) in read {
        let written = match found {
            Read::Written(written) if !written.authors.is_empty() => written,
            Read::Written(_) => {
                unread.push(UnreadView {
                    url,
                    reason: "no-author".to_owned(),
                });
                continue;
            }
            Read::Unread(reason) => {
                unread.push(UnreadView {
                    url,
                    reason: reason.to_owned(),
                });
                continue;
            }
        };
        let site = site_host(&url).unwrap_or_default();
        for author in written.authors {
            let article = ArticleView {
                url: url.clone(),
                headline: written.headline.clone(),
                published_at: written.published.clone(),
            };
            let known = journalists.iter_mut().find(|journalist| {
                journalist.site == site
                    && journalist.name.to_lowercase() == author.name.to_lowercase()
            });
            match known {
                Some(journalist) => {
                    journalist.articles.push(article);
                    if journalist.author_url.is_none() {
                        journalist.author_url = author.page;
                    }
                }
                None => journalists.push(JournalistView {
                    name: author.name,
                    site: site.clone(),
                    author_url: author.page,
                    articles: vec![article],
                }),
            }
        }
    }
    journalists.sort_by(|one, other| {
        let by_count = Reverse(one.articles.len()).cmp(&Reverse(other.articles.len()));
        by_count.then_with(|| compare_names(&one.name, &other.name))
    });
    JournalistsView {
        journalists,
        unread,
    }
}

/// Find the journalists of news articles
///
/// Reads each article's own page for its byline, 20 articles at most. Keeps nothing.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/journalists",
    operation_id = "findJournalists",
    tag = "Submissions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = ArticlesInput,
    responses((status = 200, description = "Successful response.", body = JournalistsView))
)]
pub(crate) async fn find_journalists(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<ArticlesInput>,
) -> ApiResult<Json<JournalistsView>> {
    let urls = articles(input)?;
    let Opened { txn, .. } = open(&cx, &caller, id).await?;
    // Only the project is checked: the pages are read with no transaction open.
    txn.rollback().await?;
    let outbound = cx.outbound_for(&TenantScope::of(&caller));
    let reads = urls.into_iter().map(|url| {
        let outbound = &outbound;
        async move {
            let found = read(outbound, &url).await;
            (url, found)
        }
    });
    let read: Vec<(String, Read)> = stream::iter(reads).buffered(READ_AT_ONCE).collect().await;
    Ok(Json(gathered(read)))
}
