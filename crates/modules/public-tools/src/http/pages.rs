// SPDX-License-Identifier: Apache-2.0
//! Checks of an address the caller names.

use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiError, ApiResult, Body, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_page_checks::{
    Breadth, BrokenLinks, CanonicalReport, Checks, PageOutline, Refused, SitemapUrls, Waits, most,
    target,
};
use ever_pinler_plugin_api::outbound::{HttpRequest, HttpStream, Outbound, OutboundError};
use ever_pinler_robots_report::{Report, report};
use serde::{Deserialize, Serialize};
use tokio::runtime::Handle;
use url::Url;
use utoipa::openapi::RefOr;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::schema::{ObjectBuilder, Schema, Type};
use utoipa::{IntoParams, PartialSchema, ToSchema};

use super::Asked;
use super::answers::AtLimit;
use super::views::{
    BrokenLinksView, CanonicalView, OutlineView, RobotsReportView, SitemapUrlsView,
};
use crate::limits::Class;

pub(super) const TEXT_OR_ADDRESS: &str = "Send either the robots.txt text or a site address.";

/// An address as somebody typed it, without the spaces around it.
#[derive(Debug, Deserialize)]
pub(crate) struct Typed(String);

impl PartialSchema for Typed {
    fn schema() -> RefOr<Schema> {
        let trimmed = Extensions::builder().add("x-trim", true).build();
        let text = ObjectBuilder::new()
            .schema_type(Type::String)
            .min_length(Some(1))
            .max_length(Some(2048));
        text.extensions(Some(trimmed)).into()
    }
}

impl ToSchema for Typed {}

/// The page or the site to check.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct Address {
    /// A public web address. A bare host name is read as https.
    #[param(inline, example = "example.com")]
    url: Typed,
}

/// The site whose sitemaps are read, or one sitemap.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct SitemapAddress {
    /// A sitemap address, or a site address to find its sitemaps.
    #[param(inline, example = "example.com")]
    url: Typed,
}

/// The page or the site whose links are checked.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct LinksOf {
    /// A public web address. A bare host name is read as https.
    #[param(inline, example = "example.com")]
    url: Typed,
    #[serde(default)]
    #[param(inline)]
    scope: Scope,
    /// Pages to crawl in site scope.
    #[serde(default = "most_pages")]
    #[param(minimum = 1, maximum = 10, default = 10)]
    pages: usize,
}

const fn most_pages() -> usize {
    most::PAGES
}

/// How much of a site is checked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
#[schema(as = BrokenLinksScope, default = "page")]
pub(crate) enum Scope {
    #[default]
    Page,
    Site,
}

/// Give text or url.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = RobotsTxtInput)]
pub(crate) struct RobotsTxtInput {
    #[schema(nullable = false, max_length = 512_000)]
    text: Option<String>,
    /// A site address. Its /robots.txt is read.
    #[schema(nullable = false, min_length = 1, max_length = 2048, extensions(("x-trim" = json!(true))))]
    url: Option<String>,
    /// The paths to test. The start page when there are none.
    #[serde(default)]
    #[schema(value_type = Vec<RobotsPath>, inline, max_items = 20, default = json!(["/"]))]
    paths: Vec<String>,
    /// The crawlers to test. The best known ones when there are none.
    #[serde(default)]
    #[schema(value_type = Vec<CrawlerName>, inline, max_items = 20)]
    crawlers: Vec<String>,
}

/// A path of a site.
#[derive(ToSchema)]
#[schema(max_length = 2048)]
#[expect(dead_code, reason = "the document shows it; it is read as a text")]
struct RobotsPath(String);

/// The name of a crawler.
#[derive(ToSchema)]
#[schema(min_length = 1, max_length = 80)]
#[expect(dead_code, reason = "the document shows it; it is read as a text")]
struct CrawlerName(String);

/// The report of a robots file and where its text came from.
#[derive(Debug, Serialize)]
pub(crate) struct RobotsReport {
    source: Option<String>,
    #[serde(flatten)]
    report: Report,
}

impl Asked {
    /// Runs a check of an address. An address nobody can read is refused before it counts.
    ///
    /// Each check has a thread of its own: a page made to be hard to read keeps nobody else waiting. It counts as one
    /// that runs until it is done, also when the caller went away.
    async fn check<T: Send + 'static>(
        &self,
        class: Class,
        address: &str,
        check: impl AsyncFnOnce(Checks, Url) -> Result<T, Refused> + Send + 'static,
    ) -> ApiResult<T> {
        let cx = self.on()?.clone();
        let address = target(address).map_err(|refused| unread(&refused))?;
        let running = self.start(class)?;
        let checks = Checks::new(Arc::new(Through(cx)), Arc::new(Waits::from_now()));
        let here = Handle::current();
        let work = move || {
            let done = here.block_on(check(checks, address));
            drop(running);
            done
        };
        let done = tokio::task::spawn_blocking(work).await;
        done.map_err(ApiError::internal)?
            .map_err(|refused| unread(&refused))
    }
}

/// The address or the site is the reason, so the caller can mend it. The sentence says how.
fn unread(refused: &Refused) -> ApiError {
    let sentence = refused.to_string();
    let problem = Problem::new(422, "check_failed", sentence);
    problem.with("statusCode", 422).into()
}

/// The guarded client of the host.
struct Through(ModuleContext);

#[async_trait]
impl Outbound for Through {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        self.0.outbound().open(request).await
    }

    async fn text_records(&self, name: &str) -> Result<Vec<String>, OutboundError> {
        self.0.outbound().text_records(name).await
    }
}

/// Read the H1 to H6 outline of a public page as text, Markdown and HTML, with heading problems
///
/// Fetches the page as Pinler's crawler, which obeys robots.txt. Private and loopback addresses are refused.
#[utoipa::path(
    get,
    path = "/v1/public-tools/outline",
    operation_id = "extractPageOutline",
    tag = "Free tools",
    params(Address),
    responses(
        (status = 200, description = "Outline of the page.", body = OutlineView),
        AtLimit
    )
)]
pub(crate) async fn extract_page_outline(
    asked: Asked,
    Query(address): Query<Address>,
) -> ApiResult<Json<PageOutline>> {
    let check = async |checks: Checks, page: Url| checks.outline(&page).await;
    let outline = asked.check(Class::Check, &address.url.0, check).await?;
    Ok(Json(outline))
}

/// List the page addresses in a sitemap, a sitemap index, or the sitemaps a site declares
///
/// Pass a sitemap address, or a site address to read the sitemaps its robots.txt declares or /sitemap.xml. Image and
/// video entries are left out. Up to 5,000 addresses from 25 sitemap files.
#[utoipa::path(
    get,
    path = "/v1/public-tools/sitemap-urls",
    operation_id = "extractSitemapUrls",
    tag = "Free tools",
    params(SitemapAddress),
    responses(
        (status = 200, description = "Page addresses found.", body = SitemapUrlsView),
        AtLimit
    )
)]
pub(crate) async fn extract_sitemap_urls(
    asked: Asked,
    Query(address): Query<SitemapAddress>,
) -> ApiResult<Json<SitemapUrls>> {
    let check = async |checks: Checks, site: Url| checks.sitemap_urls(&site).await;
    let urls = asked.check(Class::Check, &address.url.0, check).await?;
    Ok(Json(urls))
}

/// Check a page's canonical declarations and follow the canonical chain
///
/// Reads link elements and the Link header. Reports several or conflicting canonicals, canonicals in the body, relative
/// and cross-site canonicals, and loops, redirects, errors and noindex along the chain (up to 5 pages).
#[utoipa::path(
    get,
    path = "/v1/public-tools/canonical",
    operation_id = "checkCanonical",
    tag = "Free tools",
    params(Address),
    responses(
        (status = 200, description = "Canonical findings.", body = CanonicalView),
        AtLimit
    )
)]
pub(crate) async fn check_canonical(
    asked: Asked,
    Query(address): Query<Address>,
) -> ApiResult<Json<CanonicalReport>> {
    let check = async |checks: Checks, page: Url| checks.canonical(&page).await;
    let report = asked.check(Class::Check, &address.url.0, check).await?;
    Ok(Json(report))
}

/// Check the links on one page, or on up to 10 pages of a site
///
/// Each link gets one request for its status, with redirects followed. Site pages are crawled within robots.txt. Up to
/// 150 links on a page or 200 on a site.
#[utoipa::path(
    get,
    path = "/v1/public-tools/broken-links",
    operation_id = "checkBrokenLinks",
    tag = "Free tools",
    params(LinksOf),
    responses(
        (status = 200, description = "Link results.", body = BrokenLinksView),
        AtLimit
    )
)]
pub(crate) async fn check_broken_links(
    asked: Asked,
    Query(LinksOf { url, scope, pages }): Query<LinksOf>,
) -> ApiResult<Json<BrokenLinks>> {
    let (class, breadth) = match scope {
        Scope::Page => (Class::Check, Breadth::Page),
        Scope::Site => (Class::Site, Breadth::Site),
    };
    let check =
        async move |checks: Checks, start: Url| checks.broken_links(&start, breadth, pages).await;
    let links = asked.check(class, &url.0, check).await?;
    Ok(Json(links))
}

/// Validate a robots.txt and test which crawlers may fetch which paths
///
/// Pass the file text, or a site address to read its live robots.txt. Rules follow RFC 9309 with longest-match
/// precedence.
#[utoipa::path(
    post,
    path = "/v1/public-tools/robots-txt",
    operation_id = "checkRobotsTxt",
    tag = "Free tools",
    request_body = RobotsTxtInput,
    responses(
        (status = 200, description = "Issues and the crawler test matrix.", body = RobotsReportView),
        AtLimit
    )
)]
pub(crate) async fn check_robots_txt(
    asked: Asked,
    Body(input): Body<RobotsTxtInput>,
) -> ApiResult<Json<RobotsReport>> {
    let RobotsTxtInput {
        text,
        url,
        paths,
        crawlers,
    } = input;
    let (source, report) = match (text, url) {
        (Some(text), None) => {
            let work = move || (None, report(&text, &paths, &crawlers));
            asked.work(work).await?
        }
        (None, Some(url)) => {
            let check = async move |checks: Checks, site: Url| {
                let file = checks.robots_file(&site).await?;
                let report = report(&file.text, &paths, &crawlers);
                Ok((Some(file.source), report))
            };
            asked.check(Class::Check, &url, check).await?
        }
        _ => return Err(Problem::bad_request(TEXT_OR_ADDRESS).into()),
    };
    let report = report.map_err(|refused| Problem::bad_request(refused.to_string()))?;
    Ok(Json(RobotsReport { source, report }))
}
