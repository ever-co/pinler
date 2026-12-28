// SPDX-License-Identifier: Apache-2.0
//! Whether a product's own site is ready for its first submission: it answers on https, and its home page links to
//! the pages and names the pictures that directories look for. Only the home page is read; a linked page counts as
//! there without being opened.

use std::sync::LazyLock;

use ever_pinler_destinations::listing::PageState;
use ever_pinler_submissions_api::Pricing;
use regex::{Regex, RegexBuilder};
use serde::Serialize;
use url::Url;
use utoipa::ToSchema;

use crate::read::pages::ReadPage;

/// What a check looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ReadinessCheckKey)]
pub(crate) enum Key {
    /// The home page answers.
    SiteAnswers,
    /// The address of the site starts with https.
    SecureAddress,
    /// The home page links to a pricing page.
    PricingPage,
    /// The home page links to a privacy policy.
    PrivacyPage,
    /// The home page links to terms of use.
    TermsPage,
    /// The home page links to a contact page or an email address.
    ContactPage,
    /// The home page names an icon of the site.
    SiteIcon,
    /// The home page names a picture for link previews.
    ShareImage,
}

/// What a check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ReadinessCheckState)]
pub(crate) enum Found {
    /// There.
    Met,
    /// Not there.
    Missing,
    /// The site could not be read, so nobody can tell.
    Unknown,
}

/// One check of the report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Check {
    pub(crate) key: Key,
    pub(crate) found: Found,
    /// Whether the site counts as ready without it.
    pub(crate) needed: bool,
    /// The page or picture found.
    pub(crate) url: Option<String>,
}

impl Check {
    fn of(key: Key, found: Found, needed: bool) -> Self {
        Self {
            key,
            found,
            needed,
            url: None,
        }
    }

    fn at(key: Key, url: Option<String>, needed: bool) -> Self {
        let found = if url.is_some() {
            Found::Met
        } else {
            Found::Missing
        };
        Self {
            key,
            found,
            needed,
            url,
        }
    }
}

/// Words of a link to a pricing page, in the languages sites are most often written in.
const PRICING_WORDS: &[&str] = &[
    "pricing", "plans", "price", "prices", "preise", "tarifs", "precios", "prix", "prezzi",
    "precos",
];
/// Words of a link to a privacy policy.
const PRIVACY_WORDS: &[&str] = &[
    "privacy",
    "datenschutz",
    "confidentialite",
    "confidentialité",
    "privacidad",
    "privacidade",
    "gdpr",
];
/// Words of a link to terms of use.
const TERMS_WORDS: &[&str] = &[
    "terms",
    "tos",
    "agb",
    "conditions",
    "legal",
    "terminos",
    "términos",
    "cgu",
    "cgv",
];
/// Words of a link to a contact page.
const CONTACT_WORDS: &[&str] = &["contact", "kontakt", "contacto", "contatti", "support"];

/// The pages linked from the home page.
const LINKED: [(Key, &[&str]); 4] = [
    (Key::PricingPage, PRICING_WORDS),
    (Key::PrivacyPage, PRIVACY_WORDS),
    (Key::TermsPage, TERMS_WORDS),
    (Key::ContactPage, CONTACT_WORDS),
];

fn pattern(text: &str) -> Option<Regex> {
    RegexBuilder::new(text)
        .case_insensitive(true)
        .dot_matches_new_line(true)
        .build()
        .ok()
}

/// A link with its words.
static LINK: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"<a\b([^>]*)>(.*?)</a\s*>"));
/// A tag inside the words of a link.
static TAG: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"<[^>]*>"));
/// A `<link>` tag of the head.
static LINK_TAG: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"<link\b[^>]*>"));
/// A `<meta>` tag of the head.
static META_TAG: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"<meta\b[^>]*>"));

/// The attributes this reads, each with its pattern, quoted or not.
static ATTRIBUTES: LazyLock<[(&str, Option<Regex>); 5]> = LazyLock::new(|| {
    ["href", "rel", "property", "name", "content"].map(|name| {
        (
            name,
            pattern(&format!(
                r#"\s{name}\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#
            )),
        )
    })
});

/// The value of an attribute of a tag.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let (_, found) = ATTRIBUTES.iter().find(|(known, _)| *known == name)?;
    let captured = found.as_ref()?.captures(tag)?;
    let value = captured
        .get(1)
        .or_else(|| captured.get(2))
        .or_else(|| captured.get(3))?;
    let value = value.as_str().trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// The lower-case words of a text, split at anything that is not a letter or a digit.
fn words(text: &str) -> Vec<String> {
    text.split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// An address the page names, made whole against the page. Only web and email addresses count.
fn resolved(page: &Url, href: &str) -> Option<Url> {
    let address = page.join(href).ok()?;
    let usable = matches!(address.scheme(), "https" | "http" | "mailto");
    usable.then_some(address)
}

/// Whether a link's address or words name one of the words.
fn names(address: &Url, text: &str, wanted: &[&str]) -> bool {
    let place = format!(
        "{} {}",
        address.path(),
        address.fragment().unwrap_or_default()
    );
    let said = words(&place).into_iter().chain(words(text));
    said.into_iter().any(|word| wanted.contains(&word.as_str()))
}

/// The kind of page a link leads to: the first kind it names. An email address is a way to make contact.
fn kind_of(address: &Url, text: &str) -> Option<Key> {
    if address.scheme() == "mailto" {
        return Some(Key::ContactPage);
    }
    let named = LINKED
        .iter()
        .find(|(_, wanted)| names(address, text, wanted));
    named.map(|(key, _)| *key)
}

/// The first link of the page to each kind of page, with email addresses counting as a way to make contact.
fn linked_pages(html: &str, page: &Url) -> Vec<(Key, Url)> {
    let (Some(links), Some(tags)) = (LINK.as_ref(), TAG.as_ref()) else {
        return Vec::new();
    };
    let mut found: Vec<(Key, Url)> = Vec::new();
    for link in links.captures_iter(html) {
        let attributes = link.get(1).map_or("", |part| part.as_str());
        let Some(href) = attribute(&format!(" {attributes}"), "href") else {
            continue;
        };
        let Some(address) = resolved(page, &href) else {
            continue;
        };
        let inner = link.get(2).map_or("", |part| part.as_str());
        let text = tags.replace_all(inner, " ");
        let Some(kind) = kind_of(&address, &text) else {
            continue;
        };
        let known = found.iter().any(|(seen, _)| *seen == kind);
        if !known {
            found.push((kind, address));
        }
    }
    found
}

/// The icon the head names: `icon`, `shortcut icon` or `apple-touch-icon`.
fn icon(html: &str, page: &Url) -> Option<Url> {
    let tags = LINK_TAG.as_ref()?;
    tags.find_iter(html).find_map(|tag| {
        let tag = tag.as_str();
        let rel = attribute(tag, "rel").unwrap_or_default().to_lowercase();
        let is_icon = rel
            .split_whitespace()
            .any(|word| matches!(word, "icon" | "apple-touch-icon"));
        if !is_icon {
            return None;
        }
        resolved(page, &attribute(tag, "href")?)
    })
}

/// The picture link previews show: `og:image`, else `twitter:image`.
fn share_image(html: &str, page: &Url) -> Option<Url> {
    let tags = META_TAG.as_ref()?;
    let named = |wanted: &str| {
        tags.find_iter(html).find_map(|tag| {
            let tag = tag.as_str();
            let name = attribute(tag, "property").or_else(|| attribute(tag, "name"))?;
            if !name.eq_ignore_ascii_case(wanted) {
                return None;
            }
            resolved(page, &attribute(tag, "content")?)
        })
    };
    named("og:image").or_else(|| named("twitter:image"))
}

/// The address of the product's site: the website of the profile, else the project's domain on https.
pub(crate) fn address(website: Option<&str>, domain: &str) -> Option<String> {
    let website = website.map(str::trim).filter(|website| !website.is_empty());
    if let Some(website) = website {
        return Some(website.to_owned());
    }
    let domain = domain.trim().trim_end_matches('/');
    if domain.is_empty() {
        return None;
    }
    if domain.contains("://") {
        return Some(domain.to_owned());
    }
    Some(format!("https://{domain}"))
}

/// The https address the site is read at: Pinler reads other sites on https only.
pub(crate) fn readable(address: &str) -> Option<String> {
    let mut url = Url::parse(address).ok()?;
    if url.scheme() == "http" {
        url.set_scheme("https").ok()?;
    }
    (url.scheme() == "https").then(|| url.to_string())
}

/// Whether the site must link to its prices: it sells something.
fn sells(pricing: Option<Pricing>) -> bool {
    matches!(pricing, Some(Pricing::Freemium | Pricing::Paid))
}

/// The checks of the home page as it was read, in the order the report shows them.
pub(crate) fn checks(
    address: Option<&str>,
    read: Option<&ReadPage>,
    pricing: Option<Pricing>,
) -> Vec<Check> {
    let needs_prices = sells(pricing);
    let page_checks = [
        (Key::PricingPage, needs_prices),
        (Key::PrivacyPage, true),
        (Key::TermsPage, false),
        (Key::ContactPage, true),
        (Key::SiteIcon, false),
        (Key::ShareImage, false),
    ];
    let secure = match address.and_then(|address| Url::parse(address).ok()) {
        Some(url) if url.scheme() == "https" => Found::Met,
        Some(_) => Found::Missing,
        None => Found::Unknown,
    };
    let answered = read.filter(|read| read.state == PageState::Found);
    let page = answered.and_then(|read| Url::parse(&read.url).ok());
    let (Some(read), Some(page)) = (answered, page) else {
        let answers = Check::of(Key::SiteAnswers, Found::Missing, true);
        let unknown = page_checks
            .into_iter()
            .map(|(key, needed)| Check::of(key, Found::Unknown, needed));
        let first = [answers, Check::of(Key::SecureAddress, secure, true)];
        return first.into_iter().chain(unknown).collect();
    };
    let mut answers = Check::of(Key::SiteAnswers, Found::Met, true);
    answers.url = Some(page.to_string());
    let linked = linked_pages(&read.body, &page);
    let found = |key: Key| {
        let pictured = match key {
            Key::SiteIcon => icon(&read.body, &page),
            Key::ShareImage => share_image(&read.body, &page),
            _ => None,
        };
        let page = linked
            .iter()
            .find(|(seen, _)| *seen == key)
            .map(|(_, url)| url.clone());
        pictured.or(page).map(String::from)
    };
    let pages = page_checks
        .into_iter()
        .map(|(key, needed)| Check::at(key, found(key), needed));
    let first = [answers, Check::of(Key::SecureAddress, secure, true)];
    first.into_iter().chain(pages).collect()
}

/// Whether every needed check is met.
pub(crate) fn ready(checks: &[Check]) -> bool {
    checks
        .iter()
        .filter(|check| check.needed)
        .all(|check| check.found == Found::Met)
}

#[cfg(test)]
mod tests {
    use ever_pinler_destinations::listing::PageState;
    use ever_pinler_submissions_api::Pricing;

    use super::{Check, Found, Key, address, checks, readable, ready};
    use crate::read::pages::ReadPage;

    fn home(body: &str) -> ReadPage {
        ReadPage {
            state: PageState::Found,
            url: "https://harbor-menu.example.com/".to_owned(),
            body: body.to_owned(),
            robots: None,
        }
    }

    fn found(checks: &[Check], key: Key) -> (Found, Option<&str>) {
        let check = checks.iter().find(|check| check.key == key);
        let check = check.unwrap_or_else(|| panic!("{key:?} is checked"));
        (check.found, check.url.as_deref())
    }

    const HOME: &str = r#"<html><head>
<link rel="shortcut icon" href="/icon.png">
<meta property="og:image" content="https://cdn.example.com/menu-board.png">
</head><body>
<nav><a href="/plans">Plans</a> <a class="nav" href='/legal/privacy-policy'>Privacy</a></nav>
<footer><a href="mailto:hello@harbor-menu.example.com">Write to us</a> <a href="/about">About</a></footer>
</body></html>"#;

    #[test]
    fn a_home_page_links_to_its_pages_and_names_its_pictures() {
        let read = home(HOME);
        let report = checks(
            Some("https://harbor-menu.example.com"),
            Some(&read),
            Some(Pricing::Paid),
        );
        let keys: Vec<Key> = report.iter().map(|check| check.key).collect();
        assert_eq!(
            keys,
            [
                Key::SiteAnswers,
                Key::SecureAddress,
                Key::PricingPage,
                Key::PrivacyPage,
                Key::TermsPage,
                Key::ContactPage,
                Key::SiteIcon,
                Key::ShareImage,
            ]
        );
        assert_eq!(
            found(&report, Key::PricingPage),
            (Found::Met, Some("https://harbor-menu.example.com/plans"))
        );
        assert_eq!(
            found(&report, Key::PrivacyPage),
            (
                Found::Met,
                Some("https://harbor-menu.example.com/legal/privacy-policy")
            )
        );
        assert_eq!(
            found(&report, Key::ContactPage),
            (Found::Met, Some("mailto:hello@harbor-menu.example.com"))
        );
        assert_eq!(found(&report, Key::TermsPage), (Found::Missing, None));
        assert_eq!(
            found(&report, Key::SiteIcon),
            (Found::Met, Some("https://harbor-menu.example.com/icon.png"))
        );
        assert_eq!(
            found(&report, Key::ShareImage),
            (Found::Met, Some("https://cdn.example.com/menu-board.png"))
        );
        assert!(ready(&report), "terms are not needed");
    }

    #[test]
    fn a_free_product_needs_no_pricing_page_but_a_paid_one_does() {
        let read = home(r#"<a href="/privacy">Privacy</a><a href="/contact-us">Talk to us</a>"#);
        let free = checks(
            Some("https://harbor-menu.example.com"),
            Some(&read),
            Some(Pricing::Free),
        );
        assert!(ready(&free));
        let paid = checks(
            Some("https://harbor-menu.example.com"),
            Some(&read),
            Some(Pricing::Freemium),
        );
        assert_eq!(found(&paid, Key::PricingPage), (Found::Missing, None));
        assert!(!ready(&paid));
    }

    #[test]
    fn a_site_that_does_not_answer_leaves_its_pages_unknown() {
        let gone = ReadPage {
            state: PageState::Unreadable,
            url: "https://harbor-menu.example.com/".to_owned(),
            body: String::new(),
            robots: None,
        };
        let report = checks(Some("http://harbor-menu.example.com"), Some(&gone), None);
        assert_eq!(found(&report, Key::SiteAnswers), (Found::Missing, None));
        assert_eq!(found(&report, Key::SecureAddress), (Found::Missing, None));
        assert_eq!(found(&report, Key::PrivacyPage), (Found::Unknown, None));
        assert!(!ready(&report));
        let nowhere = checks(None, None, None);
        assert_eq!(found(&nowhere, Key::SecureAddress), (Found::Unknown, None));
    }

    #[test]
    fn the_address_is_the_website_else_the_domain_and_is_read_on_https() {
        assert_eq!(
            address(
                Some("https://harbor-menu.example.com/"),
                "harbor.example.com"
            )
            .as_deref(),
            Some("https://harbor-menu.example.com/")
        );
        assert_eq!(
            address(None, "harbor.example.com").as_deref(),
            Some("https://harbor.example.com")
        );
        assert_eq!(address(Some(" "), "").as_deref(), None);
        assert_eq!(
            readable("http://harbor.example.com/menu").as_deref(),
            Some("https://harbor.example.com/menu")
        );
        assert_eq!(readable("ftp://harbor.example.com").as_deref(), None);
    }
}
