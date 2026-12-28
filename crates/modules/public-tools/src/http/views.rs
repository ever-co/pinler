// SPDX-License-Identifier: Apache-2.0
//! What the document shows of the answers that come from a library. A test compares them with real answers.
#![expect(
    dead_code,
    reason = "the document shows these types; the answers are those of the libraries"
)]

use utoipa::ToSchema;

/// Something a check found.
#[derive(ToSchema)]
#[schema(as = PublicToolFinding)]
pub(crate) struct FindingView {
    #[schema(inline)]
    severity: SeverityView,
    /// What it is, for programs.
    code: String,
    /// What it is, for people.
    message: String,
}

#[derive(ToSchema)]
#[schema(rename_all = "lowercase")]
pub(crate) enum SeverityView {
    Error,
    Warning,
    Ok,
}

/// The headings of a page.
#[derive(ToSchema)]
#[schema(as = PageOutline, rename_all = "camelCase")]
pub(crate) struct OutlineView {
    #[schema(format = Uri)]
    url: String,
    #[schema(format = Uri)]
    final_url: String,
    status: u16,
    #[schema(required = true)]
    title: Option<String>,
    #[schema(inline)]
    headings: Vec<HeadingView>,
    /// True when the page has more than 500 headings.
    limited: bool,
    #[schema(inline)]
    outline: OutlineTexts,
    findings: Vec<FindingView>,
}

#[derive(ToSchema)]
pub(crate) struct HeadingView {
    #[schema(minimum = 1, maximum = 6)]
    level: u8,
    text: String,
    #[schema(required = true)]
    id: Option<String>,
}

#[derive(ToSchema)]
pub(crate) struct OutlineTexts {
    text: String,
    markdown: String,
    html: String,
}

/// The page addresses a site lists.
#[derive(ToSchema)]
#[schema(as = SitemapUrls, rename_all = "camelCase")]
pub(crate) struct SitemapUrlsView {
    #[schema(format = Uri)]
    url: String,
    #[schema(inline)]
    source: SitemapSourceView,
    #[schema(inline)]
    sitemaps: Vec<SitemapView>,
    #[schema(inline)]
    urls: Vec<UriView>,
    total: usize,
    limited: bool,
    /// Entries that were invalid or on another site.
    skipped_locations: usize,
    notes: Vec<String>,
}

#[derive(ToSchema)]
#[schema(format = Uri)]
pub(crate) struct UriView(String);

#[derive(ToSchema)]
pub(crate) enum SitemapSourceView {
    #[schema(rename = "configured")]
    Given,
    #[schema(rename = "robots.txt")]
    RobotsFile,
    #[schema(rename = "conventional")]
    UsualAddress,
}

#[derive(ToSchema)]
pub(crate) struct SitemapView {
    url: String,
    /// urlset, sitemapindex, Already read or Unavailable.
    result: String,
    #[schema(required = true)]
    entries: Option<usize>,
    #[schema(required = true)]
    reason: Option<String>,
}

/// The canonical of a page and where it leads.
#[derive(ToSchema)]
#[schema(as = CanonicalReport, rename_all = "camelCase")]
pub(crate) struct CanonicalView {
    #[schema(format = Uri)]
    url: String,
    #[schema(format = Uri)]
    final_url: String,
    status: u16,
    site_redirects: Vec<String>,
    /// Robots directives from meta tags and the X-Robots-Tag header.
    #[schema(required = true)]
    robots: Option<String>,
    #[schema(inline)]
    declarations: Vec<DeclarationView>,
    #[schema(inline)]
    chain: Vec<HopView>,
    findings: Vec<FindingView>,
}

#[derive(ToSchema)]
#[schema(rename_all = "camelCase")]
pub(crate) struct DeclarationView {
    #[schema(inline)]
    source: DeclaredInView,
    href: String,
    #[schema(required = true)]
    resolved: Option<String>,
    in_head: bool,
}

#[derive(ToSchema)]
#[schema(rename_all = "lowercase")]
pub(crate) enum DeclaredInView {
    Html,
    Header,
}

#[derive(ToSchema)]
#[schema(rename_all = "camelCase")]
pub(crate) struct HopView {
    url: String,
    #[schema(required = true)]
    final_url: Option<String>,
    #[schema(required = true)]
    status: Option<u16>,
    #[schema(required = true)]
    canonical: Option<String>,
    noindex: bool,
    #[schema(required = true)]
    reason: Option<String>,
}

/// The links of a page or a site.
#[derive(ToSchema)]
#[schema(as = BrokenLinksReport, rename_all = "camelCase")]
pub(crate) struct BrokenLinksView {
    #[schema(format = Uri)]
    url: String,
    #[schema(format = Uri)]
    final_url: String,
    #[schema(inline)]
    scope: super::pages::Scope,
    #[schema(inline)]
    pages: Vec<PageReadView>,
    #[schema(inline)]
    links: Vec<LinkView>,
    #[schema(inline)]
    summary: SummaryView,
    #[schema(inline)]
    limits: LinkLimitsView,
    notes: Vec<String>,
}

#[derive(ToSchema)]
pub(crate) struct PageReadView {
    url: String,
    #[schema(required = true)]
    status: Option<u16>,
    links: usize,
    #[schema(required = true)]
    reason: Option<String>,
}

#[derive(ToSchema)]
#[schema(rename_all = "camelCase")]
pub(crate) struct LinkView {
    url: String,
    #[schema(required = true)]
    status: Option<u16>,
    #[schema(required = true)]
    final_url: Option<String>,
    redirects: u32,
    #[schema(inline)]
    outcome: OutcomeView,
    #[schema(required = true)]
    reason: Option<String>,
    text: String,
    internal: bool,
    found_on: Vec<String>,
}

#[derive(ToSchema)]
pub(crate) enum OutcomeView {
    #[schema(rename = "ok")]
    Ok,
    #[schema(rename = "redirected")]
    Redirected,
    #[schema(rename = "broken")]
    Broken,
    #[schema(rename = "blocked")]
    Blocked,
    #[schema(rename = "error")]
    Error,
    #[schema(rename = "not checked")]
    NotChecked,
}

#[derive(ToSchema)]
#[schema(rename_all = "camelCase")]
pub(crate) struct SummaryView {
    total: usize,
    ok: usize,
    redirected: usize,
    broken: usize,
    blocked: usize,
    errors: usize,
    not_checked: usize,
    /// Mail, phone, script and same-page links.
    skipped: usize,
}

#[derive(ToSchema)]
#[schema(rename_all = "camelCase")]
pub(crate) struct LinkLimitsView {
    links: usize,
    pages: usize,
    pages_limited: bool,
}

/// A robots file, its problems and who may read what.
#[derive(ToSchema)]
#[schema(as = RobotsTxtReport)]
pub(crate) struct RobotsReportView {
    /// The robots.txt address read, when url was given.
    #[schema(required = true)]
    source: Option<String>,
    text: String,
    #[schema(inline)]
    groups: Vec<GroupView>,
    #[schema(inline)]
    sitemaps: Vec<SitemapLineView>,
    #[schema(inline)]
    issues: Vec<RobotsIssueView>,
    #[schema(inline)]
    matrix: Vec<MatrixRowView>,
}

#[derive(ToSchema)]
#[schema(rename_all = "camelCase")]
pub(crate) struct GroupView {
    user_agents: Vec<String>,
    #[schema(inline)]
    rules: Vec<RuleView>,
    #[schema(nullable = false)]
    crawl_delay: Option<f64>,
    line: usize,
}

#[derive(ToSchema)]
pub(crate) struct RuleView {
    #[schema(inline)]
    r#type: RuleKindView,
    path: String,
    line: usize,
}

#[derive(ToSchema)]
#[schema(rename_all = "lowercase")]
pub(crate) enum RuleKindView {
    Allow,
    Disallow,
}

#[derive(ToSchema)]
pub(crate) struct SitemapLineView {
    url: String,
    line: usize,
}

#[derive(ToSchema)]
pub(crate) struct RobotsIssueView {
    line: usize,
    #[schema(inline)]
    severity: RobotsSeverityView,
    message: String,
}

#[derive(ToSchema)]
#[schema(rename_all = "lowercase")]
pub(crate) enum RobotsSeverityView {
    Error,
    Warning,
}

#[derive(ToSchema)]
pub(crate) struct MatrixRowView {
    path: String,
    #[schema(inline)]
    results: Vec<CrawlerResultView>,
}

#[derive(ToSchema)]
#[schema(rename_all = "camelCase")]
pub(crate) struct CrawlerResultView {
    crawler: String,
    allowed: bool,
    #[schema(required = true)]
    rule_text: Option<String>,
    #[schema(required = true)]
    line: Option<usize>,
}
