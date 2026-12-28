// SPDX-License-Identifier: Apache-2.0
//! What Pinler checks before a person can approve an article. A blocking check holds the approval. A warning is shown and
//! left to the person.

mod patterns;
mod text;
mod tool;

use ever_pinler_article_output::Article;
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::length::utf16_units;
use ever_pinler_text_rules::words::{first_mention, mentions};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

pub(crate) use text::word_count;

/// How many characters of a title a page of results shows.
pub(crate) const SHOWN_TITLE: usize = 60;
/// The fewest and the most characters of a meta description a page of results shows well.
pub(crate) const SHOWN_META: (usize, usize) = (70, 160);
/// An article with fewer words than this is short.
pub(crate) const SHORT_ARTICLE_WORDS: usize = 300;
const LEAD_WORDS: usize = 100;

/// Whether a check holds the approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Severity {
    /// The article cannot be approved.
    Blocking,
    /// Worth a look.
    Warning,
}

/// One thing a check found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = ArticleCheck)]
pub(crate) struct Check {
    /// Which check it is.
    #[schema(value_type = String)]
    pub(crate) code: String,
    pub(crate) severity: Severity,
    /// What is wrong and what to do.
    pub(crate) message: String,
}

/// The checks of an article as they are stored.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Checks(pub(crate) Vec<Check>);

/// What a draft is held against.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Context<'a> {
    /// The query of the headline.
    pub(crate) keyword: Option<&'a str>,
    pub(crate) avoid: &'a [String],
    pub(crate) excluded_competitors: &'a [String],
    /// The domain of the project, when its site has another page the article could link to.
    pub(crate) linkable_domain: Option<&'a str>,
    /// The story the article reports on.
    pub(crate) story: Option<&'a str>,
    /// The video the article is written from.
    pub(crate) video: Option<&'a str>,
}

impl Checks {
    /// The ones that hold the approval.
    pub(crate) fn blocking(&self) -> impl Iterator<Item = &Check> {
        let checks = self.0.iter();
        checks.filter(|check| check.severity == Severity::Blocking)
    }
}

pub(crate) fn blocking(code: &str, message: impl Into<String>) -> Check {
    found(code, Severity::Blocking, message.into())
}

pub(crate) fn warning(code: &str, message: impl Into<String>) -> Check {
    found(code, Severity::Warning, message.into())
}

fn found(code: &str, severity: Severity, message: String) -> Check {
    Check {
        code: code.to_owned(),
        severity,
        message,
    }
}

/// Every check of an article, the blocking ones first.
pub(crate) fn of_article(article: &Article<'_>, context: Context<'_>) -> Checks {
    let mut checks = of_names(article, context);
    checks.extend(of_safety(article.markdown));
    if let Some(tool) = article.tool {
        checks.extend(tool::checks(&tool.html));
    }
    checks.extend(of_results(article));
    checks.extend(of_source(article.markdown, context));
    checks.extend(of_structure(article, context));
    // The order within each kind stays.
    checks.sort_by_key(|check| check.severity == Severity::Warning);
    Checks(checks)
}

/// Names and topics the project keeps out of its articles.
fn of_names(article: &Article<'_>, context: Context<'_>) -> Vec<Check> {
    let (title, html) = article
        .tool
        .map_or(("", ""), |tool| (&tool.title, &tool.html));
    let published = [
        article.title,
        article.meta_description,
        article.markdown,
        title,
        html,
    ];
    let published = published.join("\n");
    let competitor = first_mention(&published, context.excluded_competitors).map(|name| {
        let sentence = format!("Mentions \"{name}\", which the content settings exclude.");
        blocking("excluded-competitor", sentence)
    });
    let topic = first_mention(&published, context.avoid).map(|topic| {
        let sentence = format!("Mentions \"{topic}\", a topic the content settings avoid.");
        blocking("avoided-topic", sentence)
    });
    competitor.into_iter().chain(topic).collect()
}

fn of_safety(markdown: &str) -> Vec<Check> {
    let links = text::links(markdown);
    let unsafe_link = links.iter().find_map(|link| text::unsafe_scheme(link));
    let link = unsafe_link.map(|scheme| {
        let sentence =
            format!("A link uses \"{scheme}:\". Links may only use http, https or mailto.");
        blocking("unsafe-link", sentence)
    });
    let sentence =
        "The body embeds a script, frame, form or event handler. Remove it before approval.";
    let html = text::embeds_code(markdown).then(|| blocking("unsafe-html", sentence));
    link.into_iter().chain(html).collect()
}

/// How the article looks in search results.
fn of_results(article: &Article<'_>) -> Vec<Check> {
    let mut checks = Vec::new();
    let meta = utf16_units(trim(article.meta_description));
    let (short, long) = SHOWN_META;
    if meta == 0 {
        let sentence = "Write a meta description. Search results show it under the title.";
        checks.push(blocking("missing-meta-description", sentence));
    } else if !(short..=long).contains(&meta) {
        let sentence = format!(
            "The meta description has {meta} characters. Results show about {short} to {long}."
        );
        checks.push(warning("meta-description-length", sentence));
    }
    let title = utf16_units(article.title);
    if title > SHOWN_TITLE {
        let sentence = format!(
            "The title has {title} characters. Results cut titles past about {SHOWN_TITLE}."
        );
        checks.push(warning("long-title", sentence));
    }
    checks
}

/// The story or the video the article is written from has to be in it.
fn of_source(markdown: &str, context: Context<'_>) -> Option<Check> {
    if let Some(video) = context
        .video
        .filter(|video| !text::shows_video(markdown, video))
    {
        let sentence = format!(
            "The article does not show the video it is written from ({video}). Put its address alone on a line after the opening paragraph."
        );
        return Some(blocking("source-missing", sentence));
    }
    let story = context.story?;
    let sentence = format!(
        "The article does not link the story it reports on ({story}). Link it where the article first uses it."
    );
    let links = text::links_to(markdown, story);
    (!links).then(|| blocking("source-missing", sentence))
}

fn of_structure(article: &Article<'_>, context: Context<'_>) -> Vec<Check> {
    let markdown = article.markdown;
    let mut checks = Vec::new();
    let words = word_count(markdown);
    if words < SHORT_ARTICLE_WORDS {
        let sentence = format!("The article has only {words} words.");
        checks.push(warning("short-article", sentence));
    }
    if text::has_top_heading(markdown) {
        let sentence = "The body has its own top heading. The title is already the page heading, so use ## for sections.";
        checks.push(warning("extra-top-heading", sentence));
    }
    if words >= SHORT_ARTICLE_WORDS && !text::has_sections(markdown) {
        let sentence = "Split the article with ## section headings.";
        checks.push(warning("no-sections", sentence));
    }
    let keyword = context
        .keyword
        .map(trim)
        .filter(|keyword| !keyword.is_empty());
    if let Some(keyword) = keyword {
        let lead = text::lead(markdown, LEAD_WORDS);
        if !mentions(article.title, keyword) && !mentions(&lead, keyword) {
            let sentence = format!(
                "The query \"{keyword}\" appears in neither the title nor the first {LEAD_WORDS} words."
            );
            checks.push(warning("keyword-missing", sentence));
        }
    }
    let figures = text::unsourced_figures(markdown);
    if article.sources.is_empty() && figures > 0 {
        let sentence = format!(
            "{figures} paragraph(s) give a figure with no link, and the article lists no source."
        );
        checks.push(warning("unsourced-figures", sentence));
    }
    let domain = context.linkable_domain;
    if let Some(domain) = domain.filter(|domain| !text::links_to_site(markdown, domain)) {
        let sentence = format!(
            "The article links to no other page of {domain}. Link the pages that help the reader."
        );
        checks.push(warning("no-internal-links", sentence));
    }
    checks
}

#[cfg(test)]
mod tests;
