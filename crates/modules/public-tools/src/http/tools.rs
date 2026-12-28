// SPDX-License-Identifier: Apache-2.0
//! The tools agents get of the operations, with the descriptions of the old tools. A refusal is told in its own words,
//! since an agent has to know what was wrong or how long to wait.

use ever_pinler_core::name::ToolName;
use ever_pinler_plugin_api::tool::{RefusalStyle, ToolHints, ToolNote};

const DEFAULT: &str =
    "The operation says what it takes when nothing is sent, as the old API document did.";
/// The longest wait for an answer. A check of the links of a site takes up to 75 seconds.
const WAIT_SECONDS: u32 = 100;

fn note(name: &'static str, description: &str) -> ToolNote {
    ToolNote::new(ToolName::from_static(name))
        .description(description)
        .refusal(RefusalStyle::Message)
        .wait_seconds(WAIT_SECONDS)
}

/// A tool that reads nothing outside of Pinler.
fn offline(name: &'static str, description: &str) -> ToolNote {
    note(name, description).hints(ToolHints::reads().open_world(false))
}

/// A tool that reads the site an agent names.
fn online(name: &'static str, description: &str) -> ToolNote {
    note(name, description).hints(ToolHints::reads().open_world(true))
}

pub(crate) fn extract_page_outline() -> ToolNote {
    online(
        "extract_page_outline",
        "Read the H1 to H6 outline of a public page as text, Markdown and HTML, with missing H1, several H1 and skipped levels flagged.",
    )
    .trim(&["url"])
}

pub(crate) fn extract_sitemap_urls() -> ToolNote {
    online(
        "extract_sitemap_urls",
        "List page addresses from a sitemap or sitemap index, or from the sitemaps a site declares. Image entries are left out. Up to 5,000 addresses.",
    )
    .trim(&["url"])
}

pub(crate) fn check_canonical() -> ToolNote {
    online(
        "check_canonical",
        "Check the canonical declarations of a page and follow the canonical chain: several or conflicting tags, tags in the body, cross-site targets, loops, redirects, errors and noindex.",
    )
    .trim(&["url"])
}

pub(crate) fn check_broken_links() -> ToolNote {
    online(
        "check_broken_links",
        "Check the links on one page, or crawl up to 10 pages of a site within robots.txt and check their links. Reports broken, redirected and blocked links and where each appears.",
    )
    .trim(&["url"])
    .differs("scope", DEFAULT)
    .differs("pages", DEFAULT)
}

pub(crate) fn check_robots_txt() -> ToolNote {
    online(
        "check_robots_txt",
        "Validate a robots.txt, from its text or from a site address, and test which crawlers may fetch which paths.",
    )
    .differs("paths", DEFAULT)
    .differs(
        "url",
        "The old operation refused an empty address too, and the operation says so now.",
    )
}

pub(crate) fn list_public_tools() -> ToolNote {
    offline(
        "list_public_tools",
        "List the free SEO checks, whether each is set up on this installation, and their rate limits.",
    )
    .no_outside_text()
}

pub(crate) fn get_crawler_identity() -> ToolNote {
    offline(
        "get_crawler_identity",
        "Read the user agent and robots.txt token of Pinler's crawler, and any addresses the operator publishes for it.",
    )
    .no_outside_text()
}

pub(crate) fn build_structured_data() -> ToolNote {
    offline(
        "build_structured_data",
        "Build JSON-LD and list missing or invalid fields. kind article: Article, BlogPosting or NewsArticle with headline, dates, images, authors and publisher. kind faq: FAQPage from question and answer pairs. kind qa: QAPage for one question with its answers.",
    )
    .differs(
        "fields",
        "All three forms are objects. The operation says so of the field too, as the old API document did.",
    )
}

pub(crate) fn analyze_readability() -> ToolNote {
    offline(
        "analyze_readability",
        "Score English text with the Flesch-Kincaid grade and reading ease, and list long sentences and tips.",
    )
}

pub(crate) fn suggest_titles() -> ToolNote {
    offline(
        "suggest_titles",
        "Suggest title tags for a keyword with the operator's writing model. Unavailable until the operator sets one up.",
    )
    .trim(&["keyword"])
    .differs("tone", DEFAULT)
}

pub(crate) fn suggest_meta_descriptions() -> ToolNote {
    offline(
        "suggest_meta_descriptions",
        "Suggest meta descriptions of 120 to 155 characters for a page with the operator's writing model. Unavailable until the operator sets one up.",
    )
    .trim(&["title"])
}

pub(crate) fn check_keyword_difficulty() -> ToolNote {
    offline(
        "check_keyword_difficulty",
        "Read difficulty (0 to 100), search volume and competition for up to 10 keywords with the operator's keyword data account.",
    )
    .trim(&["keywords[]"])
    .differs("market", DEFAULT)
    .differs("language", DEFAULT)
}
