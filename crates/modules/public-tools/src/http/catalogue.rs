// SPDX-License-Identifier: Apache-2.0
//! Which tools this installation has, and how its crawler names itself.

use axum::Json;
use ever_pinler_http::ApiResult;
use ever_pinler_page_checks::{LONGEST_CRAWL_DELAY_SECONDS, ROBOTS_TOKEN, USER_AGENT, most};
use serde::Serialize;
use utoipa::ToSchema;

use super::Asked;
use crate::limits::Class;
use crate::model::Model;
use crate::{keyword_supplier, settings};

/// The free tools and the sizes they keep to.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PublicToolCatalog)]
pub(crate) struct Catalogue {
    tools: Vec<Entry>,
    limits: Sizes,
}

/// One tool.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PublicToolEntry)]
pub(crate) struct Entry {
    id: &'static str,
    /// False when the tool needs an operator key that is not set.
    available: bool,
    /// How many checks one caller may start in how many minutes. Null: any number.
    #[schema(required = true)]
    limit: Option<CallerLimit>,
}

/// The limit of one caller.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PublicToolLimit)]
pub(crate) struct CallerLimit {
    per_client: u32,
    window_minutes: i64,
}

/// The most a check reads.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PublicToolSizes)]
pub(crate) struct Sizes {
    links_per_page: usize,
    links_per_site: usize,
    site_pages: usize,
    sitemap_urls: usize,
    keywords: usize,
}

const SIZES: Sizes = Sizes {
    links_per_page: most::LINKS_OF_A_PAGE,
    links_per_site: most::LINKS_OF_A_SITE,
    site_pages: most::PAGES,
    sitemap_urls: most::SITEMAP_URLS,
    keywords: 10,
};

/// How the crawler of this installation names itself.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = CrawlerIdentity)]
pub(crate) struct Crawler {
    #[schema(example = "EverPinler/0.1")]
    user_agent: &'static str,
    #[schema(example = "EverPinler")]
    robots_token: &'static str,
    obeys_robots_txt: bool,
    /// A longer Crawl-delay stops the crawl instead of slowing it.
    max_crawl_delay_seconds: u32,
    /// Addresses the operator publishes for its crawler. Empty when none are published.
    addresses: Vec<String>,
}

/// List the free tools, whether each is set up on this installation, and their limits
///
/// Needs no account. A workspace credential is optional; with one, limits are counted per workspace instead of per network.
#[utoipa::path(
    get,
    path = "/v1/public-tools",
    operation_id = "listPublicTools",
    tag = "Free tools",
    responses((status = 200, description = "Tools and limits.", body = Catalogue))
)]
pub(crate) async fn list_public_tools(asked: Asked) -> ApiResult<Json<Catalogue>> {
    let cx = asked.on()?;
    let writes = Model::of(cx.env()).is_some();
    let looks_up = keyword_supplier::of_the_operator(cx).await?.is_some();
    let tool = |id, class: Option<Class>, available| Entry {
        id,
        available,
        limit: class.map(|class| CallerLimit {
            per_client: class.rule().for_a_caller,
            window_minutes: class.rule().window.whole_minutes(),
        }),
    };
    // The website shows only the tools that are available.
    let tools = vec![
        tool("outline", Some(Class::Check), true),
        tool("sitemap-urls", Some(Class::Check), true),
        tool("canonical", Some(Class::Check), true),
        tool("broken-links-page", Some(Class::Check), true),
        tool("broken-links-site", Some(Class::Site), true),
        tool("robots-txt", Some(Class::Check), true),
        tool("structured-data", Some(Class::Text), true),
        tool("readability", Some(Class::Text), true),
        tool("title-ideas", Some(Class::Model), writes),
        tool("meta-descriptions", Some(Class::Model), writes),
        tool("keyword-difficulty", Some(Class::Keywords), looks_up),
        tool("crawler", None, true),
    ];
    let limits = SIZES;
    Ok(Json(Catalogue { tools, limits }))
}

/// Read the user agent and robots.txt token Pinler's crawler sends, and its published addresses
#[utoipa::path(
    get,
    path = "/v1/public-tools/crawler",
    operation_id = "getCrawlerIdentity",
    tag = "Free tools",
    responses((status = 200, description = "Crawler identity.", body = Crawler))
)]
pub(crate) async fn get_crawler_identity(asked: Asked) -> ApiResult<Json<Crawler>> {
    let cx = asked.on()?;
    let crawler = Crawler {
        user_agent: USER_AGENT,
        robots_token: ROBOTS_TOKEN,
        obeys_robots_txt: true,
        max_crawl_delay_seconds: LONGEST_CRAWL_DELAY_SECONDS,
        addresses: settings::crawler_addresses(cx.env()),
    };
    Ok(Json(crawler))
}
