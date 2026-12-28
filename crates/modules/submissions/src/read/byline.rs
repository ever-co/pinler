// SPDX-License-Identifier: Apache-2.0
//! Who wrote a news article, as its own page says: the authors of its structured data, else its author meta tags, else
//! its author links. Only people count, not organisations, and an author page counts only on the article's own site.
//! Nothing else about a person is read: no email address, no phone number.

use std::sync::LazyLock;

use ever_pinler_destinations::handoff::on_site;
use regex::{Regex, RegexBuilder};
use serde_json::Value;
use url::Url;

/// The longest name that is kept: a longer one is a sentence, not a name.
const LONGEST_NAME: usize = 80;
/// The longest headline that is kept.
const LONGEST_HEADLINE: usize = 300;
/// The longest publication date that is kept.
const LONGEST_DATE: usize = 40;

/// One author of an article.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Author {
    pub(crate) name: String,
    /// The author's page on the article's own site.
    pub(crate) page: Option<String>,
}

/// What an article's page says about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Byline {
    pub(crate) authors: Vec<Author>,
    pub(crate) headline: Option<String>,
    pub(crate) published: Option<String>,
}

fn pattern(text: &str) -> Option<Regex> {
    RegexBuilder::new(text)
        .case_insensitive(true)
        .dot_matches_new_line(true)
        .build()
        .ok()
}

static META_TAG: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"<meta\b[^>]*>"));
static LINK: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"<a\b([^>]*)>(.*?)</a\s*>"));
static LINKED_DATA: LazyLock<Option<Regex>> = LazyLock::new(|| {
    pattern(r#"<script\b[^>]*\btype\s*=\s*["']?application/ld\+json["']?[^>]*>(.*?)</script\s*>"#)
});
static TITLE: LazyLock<Option<Regex>> =
    LazyLock::new(|| pattern(r"<title\b[^>]*>(.*?)</title\s*>"));
static TAG: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"<[^>]*>"));
static ATTRIBUTES: LazyLock<[(&str, Option<Regex>); 5]> = LazyLock::new(|| {
    ["name", "property", "content", "href", "rel"].map(|name| {
        let found = pattern(&format!(
            r#"\s{name}\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#
        ));
        (name, found)
    })
});

/// The value of an attribute of a tag, quoted or not.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let (_, found) = ATTRIBUTES.iter().find(|(known, _)| *known == name)?;
    let captured = found.as_ref()?.captures(tag)?;
    let value = captured
        .get(1)
        .or_else(|| captured.get(2))
        .or_else(|| captured.get(3));
    value.map(|value| decoded(value.as_str()))
}

/// The text with its common character references written out.
fn decoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        match reference(&rest[1..end]) {
            Some(character) => out.push(character),
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

fn reference(name: &str) -> Option<char> {
    let numbered = name.strip_prefix('#');
    if let Some(number) = numbered {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code);
    }
    match name {
        "amp" => Some('&'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "nbsp" => Some(' '),
        _ => None,
    }
}

/// The text of a piece of the page: tags left out, references written out, spaces made one.
fn plain(html: &str) -> String {
    let untagged = match TAG.as_ref() {
        Some(tags) => tags.replace_all(html, " ").into_owned(),
        None => html.to_owned(),
    };
    let text = decoded(&untagged);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A name as a person would write it, or none when the text is no name.
fn name_of(text: &str) -> Option<String> {
    let text = plain(text);
    let text = text
        .strip_prefix("By ")
        .or_else(|| text.strip_prefix("by "))
        .unwrap_or(&text)
        .trim();
    let has_letter = text.chars().any(char::is_alphabetic);
    let is_address = text.contains('@') || text.contains("://") || text.starts_with("www.");
    let fits = !text.is_empty() && text.chars().count() <= LONGEST_NAME;
    (has_letter && !is_address && fits).then(|| text.to_owned())
}

/// An author page: an https address on the article's own site, relative ones read against the article.
fn page_of(href: &str, article: &str) -> Option<String> {
    let base = Url::parse(article).ok()?;
    let page = base.join(href.trim()).ok()?;
    let on_https = page.scheme() == "https";
    let address = page.to_string();
    (on_https && on_site(&address, article)).then_some(address)
}

fn shortened(text: &str, longest: usize) -> Option<String> {
    let text = plain(text);
    let fits = !text.is_empty() && text.chars().count() <= longest;
    fits.then_some(text)
}

/// Every object of a piece of structured data, its graph and its lists opened.
fn nodes(value: &Value) -> Vec<&Value> {
    match value {
        Value::Array(items) => items.iter().flat_map(nodes).collect(),
        Value::Object(fields) => {
            let mut found = vec![value];
            if let Some(graph) = fields.get("@graph") {
                found.extend(nodes(graph));
            }
            found
        }
        _ => Vec::new(),
    }
}

/// Whether a node of structured data is of one of the types.
fn typed_as(node: &Value, types: &[&str]) -> bool {
    let is = |kind: &Value| kind.as_str().is_some_and(|kind| types.contains(&kind));
    match node.get("@type") {
        Some(Value::Array(kinds)) => kinds.iter().any(is),
        Some(kind) => is(kind),
        None => false,
    }
}

const ORGANISATIONS: &[&str] = &["Organization", "NewsMediaOrganization", "Corporation"];

/// The people one `author` value of structured data names.
fn authors_in(value: &Value, article: &str) -> Vec<Author> {
    match value {
        Value::Array(items) => items
            .iter()
            .flat_map(|item| authors_in(item, article))
            .collect(),
        Value::String(text) => name_of(text)
            .map(|name| Author { name, page: None })
            .into_iter()
            .collect(),
        Value::Object(_) if typed_as(value, ORGANISATIONS) => Vec::new(),
        Value::Object(_) => {
            let name = value.get("name").and_then(Value::as_str).and_then(name_of);
            let url = value.get("url").and_then(Value::as_str);
            let page = url.and_then(|url| page_of(url, article));
            name.map(|name| Author { name, page }).into_iter().collect()
        }
        _ => Vec::new(),
    }
}

/// The text of a field of structured data, when it is one.
fn field<'a>(node: &'a Value, name: &str) -> Option<&'a str> {
    node.get(name).and_then(Value::as_str)
}

/// What the structured data of the page says.
fn from_linked_data(html: &str, article: &str) -> Byline {
    let mut byline = Byline::default();
    let Some(blocks) = LINKED_DATA.as_ref() else {
        return byline;
    };
    for block in blocks.captures_iter(html) {
        let text = block.get(1).map_or("", |text| text.as_str());
        let Ok(value) = serde_json::from_str::<Value>(text.trim()) else {
            continue;
        };
        for node in nodes(&value) {
            let Some(author) = node.get("author") else {
                continue;
            };
            byline.authors.extend(authors_in(author, article));
            if byline.headline.is_none() {
                let headline = field(node, "headline");
                byline.headline = headline.and_then(|text| shortened(text, LONGEST_HEADLINE));
            }
            if byline.published.is_none() {
                let published = field(node, "datePublished");
                byline.published = published.and_then(|text| shortened(text, LONGEST_DATE));
            }
        }
    }
    byline
}

/// The contents of the meta tags whose name or property is one of the keys, in the order of the page.
fn meta(html: &str, keys: &[&str]) -> Vec<String> {
    let Some(tags) = META_TAG.as_ref() else {
        return Vec::new();
    };
    let named = |tag: &str| {
        let key = attribute(tag, "name").or_else(|| attribute(tag, "property"));
        key.is_some_and(|key| keys.contains(&key.to_lowercase().as_str()))
    };
    tags.find_iter(html)
        .map(|tag| tag.as_str())
        .filter(|tag| named(tag))
        .filter_map(|tag| attribute(tag, "content"))
        .collect()
}

/// The authors the meta tags name: `author` for the name, `article:author` for the name or the author page.
fn from_meta(html: &str, article: &str) -> Vec<Author> {
    let mut named: Vec<String> = meta(html, &["author"])
        .iter()
        .filter_map(|text| name_of(text))
        .collect();
    let mut pages = Vec::new();
    for value in meta(html, &["article:author"]) {
        let is_address = value.starts_with("http") || value.starts_with('/');
        if is_address {
            pages.extend(page_of(&value, article));
        } else {
            named.extend(name_of(&value));
        }
    }
    let one_page = match (named.len(), pages.as_slice()) {
        (1, [page]) => Some(page.clone()),
        _ => None,
    };
    named
        .into_iter()
        .map(|name| Author {
            name,
            page: one_page.clone(),
        })
        .collect()
}

/// The authors of the page's author links: `rel="author"`, with the link's text as the name.
fn from_links(html: &str, article: &str) -> Vec<Author> {
    let Some(links) = LINK.as_ref() else {
        return Vec::new();
    };
    let is_author = |attributes: &str| {
        let rel = attribute(attributes, "rel")
            .unwrap_or_default()
            .to_lowercase();
        rel.split_whitespace().any(|word| word == "author")
    };
    let mut found = Vec::new();
    for link in links.captures_iter(html) {
        let attributes = link.get(1).map_or("", |text| text.as_str());
        if !is_author(attributes) {
            continue;
        }
        let text = link.get(2).map_or("", |text| text.as_str());
        let Some(name) = name_of(text) else {
            continue;
        };
        let href = attribute(attributes, "href");
        let page = href.and_then(|href| page_of(&href, article));
        found.push(Author { name, page });
    }
    found
}

/// Each name once, the first with an author page kept.
fn each_once(authors: Vec<Author>) -> Vec<Author> {
    let mut kept: Vec<Author> = Vec::new();
    for author in authors {
        let same = kept
            .iter_mut()
            .find(|known| known.name.to_lowercase() == author.name.to_lowercase());
        match same {
            Some(known) if known.page.is_none() => known.page = author.page,
            Some(_) => {}
            None => kept.push(author),
        }
    }
    kept
}

/// The title of the page, from its sharing tags or its title element.
fn title(html: &str) -> Option<String> {
    let shared = meta(html, &["og:title"]).into_iter().next();
    let titled = || {
        let found = TITLE.as_ref()?.captures(html)?;
        found.get(1).map(|text| text.as_str().to_owned())
    };
    let text = shared.or_else(titled)?;
    shortened(&text, LONGEST_HEADLINE)
}

/// Who wrote the article on this page, with its headline and publication date when the page gives them.
pub(crate) fn byline(html: &str, article: &str) -> Byline {
    let mut found = from_linked_data(html, article);
    if found.authors.is_empty() {
        found.authors = from_meta(html, article);
    }
    if found.authors.is_empty() {
        found.authors = from_links(html, article);
    }
    found.authors = each_once(found.authors);
    if found.headline.is_none() {
        found.headline = title(html);
    }
    if found.published.is_none() {
        let published = meta(html, &["article:published_time"]).into_iter().next();
        found.published = published.and_then(|text| shortened(&text, LONGEST_DATE));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{Author, byline};

    const ARTICLE: &str = "https://www.daily.test/tech/harbor-menu";

    fn author(name: &str, page: Option<&str>) -> Author {
        Author {
            name: name.to_owned(),
            page: page.map(str::to_owned),
        }
    }

    #[test]
    fn the_structured_data_names_the_people_who_wrote_the_article() {
        let html = r#"<script type="application/ld+json">{"@context":"https://schema.org","@graph":[
            {"@type":"NewsArticle","headline":"Cafes read their hours","datePublished":"2026-12-14",
             "author":[{"@type":"Person","name":"Dana Ortiz","url":"/authors/dana-ortiz"},
                       {"@type":"Person","name":"Lee Park","url":"https://elsewhere.test/lee"},
                       {"@type":"NewsMediaOrganization","name":"Daily Test"}]}]}</script>"#;
        let found = byline(html, ARTICLE);
        let people = vec![
            author(
                "Dana Ortiz",
                Some("https://www.daily.test/authors/dana-ortiz"),
            ),
            author("Lee Park", None),
        ];
        assert_eq!(
            found.authors, people,
            "no organisation, no page on another site"
        );
        assert_eq!(found.headline.as_deref(), Some("Cafes read their hours"));
        assert_eq!(found.published.as_deref(), Some("2026-12-14"));
    }

    #[test]
    fn the_meta_tags_name_the_author_when_the_page_has_no_structured_data() {
        let html = r#"<title>Hours &amp; menus</title><meta name="author" content="By Sam O&#39;Neil">
            <meta property="article:author" content="https://daily.test/people/sam">
            <meta property="article:published_time" content="2026-12-13T08:00:00Z">"#;
        let found = byline(html, ARTICLE);
        let sam = author("Sam O'Neil", Some("https://daily.test/people/sam"));
        assert_eq!(found.authors, vec![sam]);
        assert_eq!(found.headline.as_deref(), Some("Hours & menus"));
        assert_eq!(found.published.as_deref(), Some("2026-12-13T08:00:00Z"));
    }

    #[test]
    fn an_author_link_names_the_author_when_nothing_else_does() {
        let html = r#"<p>Written by <a href="/staff/kim" rel="author"><span>Kim Lee</span></a></p>
            <a href="mailto:kim@daily.test" rel="author">kim@daily.test</a>"#;
        let found = byline(html, ARTICLE);
        let kim = author("Kim Lee", Some("https://www.daily.test/staff/kim"));
        assert_eq!(found.authors, vec![kim], "an address is no name");
    }

    #[test]
    fn a_page_without_a_person_as_author_names_nobody() {
        let html = r#"<script type="application/ld+json">{"@type":"Article","author":{"@type":"Organization","name":"Daily Test"}}</script>
            <meta name="author" content="https://daily.test/">"#;
        assert_eq!(byline(html, ARTICLE).authors, Vec::<Author>::new());
    }
}
