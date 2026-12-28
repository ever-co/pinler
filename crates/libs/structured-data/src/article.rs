// SPDX-License-Identifier: Apache-2.0
//! An article, a blog post or a news article.

use serde_json::Value;

use crate::JsonLd;
use crate::checks::Issues;
use crate::fields::{Row, clean, rows, text};

const USUAL_KIND: &str = "Article";
const KINDS: [&str; 3] = [USUAL_KIND, "BlogPosting", "NewsArticle"];
const HEADLINE_LIMIT: usize = 110;

pub(crate) fn build(fields: &Value, issues: &mut Issues) -> JsonLd {
    let kind = kind(&text(fields, "type"), issues);
    let headline = text(fields, "headline");
    check_headline(&headline, issues);
    let url = text(fields, "url");
    issues.check_address("url", "The page URL", &url);
    let images = images(&fields["imageUrls"], issues);
    let published = text(fields, "datePublished");
    let modified = text(fields, "dateModified");
    check_dates(&published, &modified, issues);
    let authors = authors(&fields["authors"], issues);
    JsonLd::page(kind)
        .with("headline", JsonLd::Text(headline))
        .with("description", JsonLd::Text(text(fields, "description")))
        .with("url", JsonLd::Text(url))
        .with("image", JsonLd::List(images))
        .with("datePublished", JsonLd::Text(published))
        .with("dateModified", JsonLd::Text(modified))
        .with("author", JsonLd::one_or_list(authors))
        .with("publisher", publisher(fields, issues))
}

fn kind(named: &str, issues: &mut Issues) -> &'static str {
    if named.is_empty() {
        return USUAL_KIND;
    }
    let known = KINDS.into_iter().find(|kind| *kind == named);
    if known.is_none() {
        issues.fail("type", "Type must be Article, BlogPosting or NewsArticle.");
    }
    known.unwrap_or(USUAL_KIND)
}

fn check_headline(headline: &str, issues: &mut Issues) {
    if headline.is_empty() {
        issues.fail(
            "headline",
            "Add a headline. It is the title search engines show.",
        );
        return;
    }
    let length = headline.chars().count();
    if length > HEADLINE_LIMIT {
        let message = format!(
            "The headline has {length} characters. Keep it to {HEADLINE_LIMIT} or fewer so it is not cut off."
        );
        issues.warn("headline", message);
    }
}

fn images(list: &Value, issues: &mut Issues) -> Vec<JsonLd> {
    let mut images = Vec::new();
    for row in rows(list) {
        let url = clean(row.value);
        let field = format!("imageUrls[{}]", row.index);
        issues.check_address(field, &format!("Image {}", row.number()), &url);
        images.push(JsonLd::Text(url));
    }
    if images.is_empty() {
        issues.warn(
            "imageUrls",
            "Add at least one image; rich results need one.",
        );
    }
    images
}

fn check_dates(published: &str, modified: &str, issues: &mut Issues) {
    let first = issues.check_date("datePublished", "datePublished", published);
    let last = issues.check_date("dateModified", "dateModified", modified);
    if published.is_empty() {
        issues.warn(
            "datePublished",
            "Add datePublished so search engines can show when the article came out.",
        );
    }
    let is_earlier = first
        .zip(last)
        .is_some_and(|(first, last)| last.is_before(&first));
    if is_earlier {
        issues.fail(
            "dateModified",
            "dateModified is earlier than datePublished. Check both dates.",
        );
    }
}

fn authors(list: &Value, issues: &mut Issues) -> Vec<JsonLd> {
    let authors: Vec<JsonLd> = rows(list).map(|row| author(row, issues)).collect();
    if authors.is_empty() {
        issues.warn(
            "authors",
            "Add at least one author so search engines can credit the article.",
        );
    }
    authors
}

fn author(row: Row<'_>, issues: &mut Issues) -> JsonLd {
    let Row { value, index } = row;
    let number = row.number();
    let name = text(value, "name");
    let url = text(value, "url");
    if name.is_empty() {
        issues.fail(
            format!("authors[{index}].name"),
            format!("Author {number} needs a name."),
        );
    }
    issues.check_address(
        format!("authors[{index}].url"),
        &format!("The URL of author {number}"),
        &url,
    );
    let is_organization = text(value, "type") == "Organization";
    JsonLd::typed(if is_organization {
        "Organization"
    } else {
        "Person"
    })
    .with("name", JsonLd::Text(name))
    .with("url", JsonLd::Text(url))
}

fn publisher(fields: &Value, issues: &mut Issues) -> Option<JsonLd> {
    let name = text(fields, "publisherName");
    let logo = text(fields, "publisherLogoUrl");
    issues.check_address("publisherLogoUrl", "The publisher logo", &logo);
    if name.is_empty() && logo.is_empty() {
        return None;
    }
    let image = JsonLd::typed("ImageObject").with("url", JsonLd::text(&*logo));
    let publisher = JsonLd::typed("Organization").with("name", JsonLd::Text(name));
    Some(publisher.with("logo", (!logo.is_empty()).then_some(image)))
}
