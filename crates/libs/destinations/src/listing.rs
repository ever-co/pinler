// SPDX-License-Identifier: Apache-2.0
//! What a page of a destination says of a product: whether it names it, its first link to the product with the words
//! that tell search engines whether to follow it, and whether the page lets search engines index it. Reading the page
//! is the module's; this reads what came back.

use std::sync::LazyLock;

pub use ever_pinler_destination_api::{ListingPage, PageState, ProductLink};
use regex::{Regex, RegexBuilder};
use url::Url;

/// Hosts that serve many products, where only the path names this one.
const SHARED_HOSTS: &[&str] = &[
    "github.com",
    "gitlab.com",
    "bitbucket.org",
    "codeberg.org",
    "npmjs.com",
    "pypi.org",
    "huggingface.co",
];

/// The crawlers whose directives count.
const CRAWLERS: &[&str] = &["robots", "googlebot", "bingbot"];

/// The opening tag of a link.
static LINK_TAG: LazyLock<Option<Regex>> = LazyLock::new(|| {
    RegexBuilder::new(r"<a\b[^>]*>")
        .case_insensitive(true)
        .build()
        .ok()
});

/// The opening tag of a meta element.
static META_TAG: LazyLock<Option<Regex>> = LazyLock::new(|| {
    RegexBuilder::new(r"<meta\b[^>]*>")
        .case_insensitive(true)
        .build()
        .ok()
});

/// What a page says, read from its body and its `X-Robots-Tag` header. Terms count as whole names or addresses; the
/// link and the index state are read only when addresses are asked for.
#[must_use]
pub fn read_page(
    body: &str,
    robots: Option<&str>,
    terms: &[String],
    addresses: &[String],
) -> ListingPage {
    let text = body.to_lowercase();
    let mentions = terms.iter().any(|term| mentioned(&text, term));
    let found = ListingPage {
        state: PageState::Found,
        mentions,
        link: None,
        indexable: None,
    };
    if addresses.is_empty() {
        return found;
    }
    let link = Some(product_link(body, addresses));
    let indexable = Some(indexable(body, robots));
    ListingPage {
        link,
        indexable,
        ..found
    }
}

/// Whether a character joins a name, so a term next to it is part of a longer one.
const fn joins_a_name(character: char) -> bool {
    character.is_ascii_lowercase() || character.is_ascii_digit() || matches!(character, '_' | '-')
}

/// Whether the text right after a term carries the name on: a name character, or a dot before one.
fn carries_on(rest: &str) -> bool {
    let mut next = rest.chars();
    match next.next() {
        Some('.') => next
            .next()
            .is_some_and(|after| after.is_ascii_lowercase() || after.is_ascii_digit()),
        Some(character) => joins_a_name(character),
        None => false,
    }
}

/// Whether a term stands in the text as a whole name or address, so `acme/pg` is not found inside `acme/pg-bridge`.
/// The text is in small letters already.
#[must_use]
pub fn mentioned(text: &str, term: &str) -> bool {
    let term = term.to_lowercase();
    let mut from = 0;
    while let Some(found) = text.get(from..).and_then(|rest| rest.find(&term)) {
        let at = from + found;
        let before = text.get(..at).and_then(|start| start.chars().next_back());
        let after = text.get(at + term.len()..).unwrap_or_default();
        let stands_alone = !before.is_some_and(joins_a_name) && !carries_on(after);
        if stands_alone {
            return true;
        }
        let step = text
            .get(at..)
            .and_then(|rest| rest.chars().next())
            .map_or(1, char::len_utf8);
        from = at + step;
    }
    false
}

/// A host without its `www.`.
fn bare_host(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

/// A website counts by its host, since a listing may link any of its pages. A shared host shows on almost every page,
/// so a website there counts with its path, and not at all without one.
fn website_address(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    let host = bare_host(parsed.host_str().unwrap_or_default()).to_owned();
    if !SHARED_HOSTS.contains(&host.as_str()) {
        return Some(host);
    }
    let path = parsed.path().trim_end_matches('/');
    if path.is_empty() {
        return None;
    }
    Some(format!("{host}{path}"))
}

/// The addresses a page shows when it lists the product: its website and its repository.
#[must_use]
pub fn product_addresses(website_url: Option<&str>, repository_url: Option<&str>) -> Vec<String> {
    let website = website_url.and_then(website_address);
    let repository =
        repository_url.map(|url| url.strip_prefix("https://").unwrap_or(url).to_owned());
    website.into_iter().chain(repository).collect()
}

/// The value of a two-digit hexadecimal escape.
fn hex_value(high: u8, low: u8) -> Option<u8> {
    let digit = |byte: u8| char::from(byte).to_digit(16);
    let value = digit(high)? * 16 + digit(low)?;
    u8::try_from(value).ok()
}

/// An address with its escapes decoded, or as it is when one of them is broken.
fn decoded(url: &str) -> String {
    let bytes = url.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        if byte != b'%' {
            out.push(byte);
            at += 1;
            continue;
        }
        let pair = bytes.get(at + 1).zip(bytes.get(at + 2));
        let Some(value) = pair.and_then(|(&high, &low)| hex_value(high, low)) else {
            return url.to_owned();
        };
        out.push(value);
        at += 3;
    }
    String::from_utf8(out).unwrap_or_else(|_| url.to_owned())
}

/// The terms a search address does not carry. A results page repeats its query, so a term the query carries proves
/// nothing about the results.
#[must_use]
pub fn unqueried(terms: &[String], search_url: &str) -> Vec<String> {
    let query = decoded(search_url).to_lowercase();
    let left = terms
        .iter()
        .filter(|term| !query.contains(&term.to_lowercase()));
    left.cloned().collect()
}

/// The pattern of one attribute of a tag, quoted or not.
fn attribute_pattern(name: &str) -> Option<Regex> {
    let pattern = format!(r#"\s{name}\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#);
    RegexBuilder::new(&pattern)
        .case_insensitive(true)
        .build()
        .ok()
}

/// The attributes this reads.
static ATTRIBUTES: LazyLock<[(&str, Option<Regex>); 4]> = LazyLock::new(|| {
    ["href", "rel", "name", "content"].map(|name| (name, attribute_pattern(name)))
});

/// The value of an attribute of a tag, quoted or not.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let (_, pattern) = ATTRIBUTES.iter().find(|(known, _)| *known == name)?;
    let captured = pattern.as_ref()?.captures(tag)?;
    let value = captured
        .get(1)
        .or_else(|| captured.get(2))
        .or_else(|| captured.get(3));
    value.map(|value| value.as_str().to_owned())
}

/// Whether a link leads to one of the addresses: to that host, or to that repository or a page inside it.
fn points_at(href: &str, addresses: &[String]) -> bool {
    let Ok(target) = Url::parse(href) else {
        return false;
    };
    let host = bare_host(target.host_str().unwrap_or_default());
    let place = format!("{host}{}", target.path()).to_lowercase();
    let place = place.trim_end_matches('/');
    addresses.iter().any(|address| {
        let wanted = address.to_lowercase();
        let inside = place.starts_with(&format!("{wanted}/"));
        place == wanted || inside
    })
}

/// The first link on the page to the product's website or repository, with the rel words that tell search engines
/// whether to follow it.
#[must_use]
pub fn product_link(html: &str, addresses: &[String]) -> Option<ProductLink> {
    let tags = LINK_TAG.as_ref()?;
    tags.find_iter(html).find_map(|tag| {
        let tag = tag.as_str();
        let href = attribute(tag, "href").filter(|href| !href.is_empty())?;
        if !points_at(&href, addresses) {
            return None;
        }
        let words = attribute(tag, "rel").unwrap_or_default().to_lowercase();
        let rel = words.split_whitespace().map(str::to_owned).collect();
        Some(ProductLink { href, rel })
    })
}

/// Whether a directive keeps a page out of search results.
fn blocking(directive: &str) -> bool {
    matches!(directive.trim(), "noindex" | "none")
}

/// Whether a part of the header blocks the page. A part may name the crawler it is for, as in `googlebot: noindex`;
/// one for another crawler is skipped.
fn header_part_blocks(part: &str) -> bool {
    let Some((crawler, directive)) = part.split_once(':') else {
        return blocking(part);
    };
    CRAWLERS.contains(&crawler.trim()) && blocking(directive)
}

/// Whether a robots meta tag of the page blocks it.
fn meta_blocks(html: &str) -> bool {
    let Some(tags) = META_TAG.as_ref() else {
        return false;
    };
    tags.find_iter(html).any(|tag| {
        let tag = tag.as_str();
        let name = attribute(tag, "name").unwrap_or_default().to_lowercase();
        if !CRAWLERS.contains(&name.as_str()) {
            return false;
        }
        let content = attribute(tag, "content").unwrap_or_default().to_lowercase();
        content.split(',').any(blocking)
    })
}

/// Whether a page lets search engines index it: neither its robots meta tags nor its `X-Robots-Tag` header ask them to
/// leave it out.
#[must_use]
pub fn indexable(html: &str, robots_header: Option<&str>) -> bool {
    let header = robots_header.unwrap_or_default().to_lowercase();
    if header.split(',').any(header_part_blocks) {
        return false;
    }
    !meta_blocks(html)
}
