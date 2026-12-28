// SPDX-License-Identifier: Apache-2.0
//! What a person asked for, checked as a whole before anything is read.

use std::borrow::Cow;

use ever_pinler_page_reader::address::{LONGEST, check_scope, is_on, led_to, without_fragment};
use ever_pinler_research_provider_api::RunRequest;
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::length::utf16_units;
use serde_json::Value;
use url::Url;

use crate::MOST_PAGES;

/// Finds pages by the links of others.
pub(crate) const LINKS: &str = "links";
/// Finds pages in the sitemaps of the site first.
pub(crate) const SITEMAPS: &str = "sitemaps";

/// The longest pasted page.
const LONGEST_PAGE: usize = 2_000_000;

/// The sentence a person reads about an input that cannot be audited.
pub(crate) type Refused = Cow<'static, str>;

/// Which sitemaps are read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Sitemaps {
    /// Those the site names.
    Found,
    /// This one.
    At(Url),
}

/// What is audited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Source {
    /// A page somebody pasted.
    Pasted(String),
    /// The site itself.
    Site {
        /// The most pages.
        pages: u8,
        /// Where pages are looked for beside the links.
        sitemaps: Option<Sitemaps>,
    },
}

/// A checked request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Asked {
    /// The page it begins at, or the address a pasted page belongs to.
    pub start: Url,
    /// The host of the project. Every name below it belongs to the site.
    pub domain: String,
    /// What is audited.
    pub source: Source,
    /// The page rule a person chose.
    pub rule: Option<String>,
}

impl Asked {
    /// Reads the values of the form.
    pub(crate) fn read(request: &RunRequest) -> Result<Self, Refused> {
        let input = &request.input;
        let pages = page_count(input.get("maxPages"))
            .ok_or("Maximum pages must be an integer from 1 to 50.")?;
        let start = text(input.get("url"), "Starting URL", 0..=LONGEST)?;
        let html = text(input.get("html"), "HTML snapshot", 1..=LONGEST_PAGE)?;
        let discovery = input.get("discovery").map(way_of_discovery).transpose()?;
        let given = text(input.get("sitemapUrl"), "Sitemap URL", 1..=LONGEST)?;
        let rule = input.get("pageRule").map(name_of_rule).transpose()?;

        let domain = host_of(&request.project.domain)?;
        let start = match start.filter(|start| !start.is_empty()) {
            Some(start) => address("Starting URL", start)?,
            None => address("Project domain", &format!("https://{domain}"))?,
        };
        if !is_on(&start, &domain) {
            return Err("The starting URL must belong to the project domain.".into());
        }
        if given.is_some() && discovery == Some(LINKS) {
            return Err("Select sitemap discovery to use a sitemap URL.".into());
        }
        let searched = given.is_some() || discovery == Some(SITEMAPS);
        let source = match html {
            Some(_) if searched => {
                let sentence = "Sitemap discovery requires a live URL audit. Remove the HTML snapshot to continue.";
                return Err(sentence.into());
            }
            Some(html) => Source::Pasted(html.to_owned()),
            None => Source::Site {
                pages,
                sitemaps: match given {
                    Some(given) => Some(Sitemaps::At(sitemap(given, &domain)?)),
                    None => searched.then_some(Sitemaps::Found),
                },
            },
        };
        let is_pasted = matches!(source, Source::Pasted(_));
        Ok(Self {
            start: if is_pasted {
                start
            } else {
                without_fragment(start)
            },
            domain,
            source,
            rule: rule.map(str::to_owned),
        })
    }
}

/// A number of pages, also one written as digits with spaces around them. A form that leaves it out asks for one page.
fn page_count(value: Option<&Value>) -> Option<u8> {
    let count = match value {
        None => Some(1),
        Some(Value::Number(number)) => {
            let number = number.as_f64();
            (1..=MOST_PAGES).find(|count| number == Some(f64::from(*count)))
        }
        Some(Value::String(digits)) => {
            let digits = trim(digits);
            let are_digits = digits.bytes().all(|digit| digit.is_ascii_digit());
            are_digits.then(|| digits.parse().ok()).flatten()
        }
        Some(_) => None,
    };
    count.filter(|count| (1..=MOST_PAGES).contains(count))
}

fn text<'a>(
    value: Option<&'a Value>,
    label: &str,
    length: std::ops::RangeInclusive<usize>,
) -> Result<Option<&'a str>, Refused> {
    let Some(value) = value else {
        return Ok(None);
    };
    let fits = |text: &&str| length.contains(&utf16_units(text));
    let text = value.as_str().filter(fits);
    text.map(Some).ok_or_else(|| {
        let (least, most) = (length.start(), length.end());
        let sentence = if *least == 0 {
            format!("{label} must be a text of at most {most} characters.")
        } else {
            format!("{label} must be a text of {least} to {most} characters.")
        };
        sentence.into()
    })
}

fn way_of_discovery(value: &Value) -> Result<&'static str, Refused> {
    let ways = [LINKS, SITEMAPS];
    let known = ways.into_iter().find(|way| value.as_str() == Some(*way));
    known.ok_or_else(|| "Page discovery must be links or sitemaps.".into())
}

fn name_of_rule(value: &Value) -> Result<&str, Refused> {
    value.as_str().ok_or_else(|| UNKNOWN_RULE.into())
}

/// The rule a person chose is none of this installation, or runs on every page anyway.
pub(crate) const UNKNOWN_RULE: &str = "Unknown optional page rule.";
/// The same, while the rules of a plugin are missing: the chosen one may be among them.
pub(crate) const UNKNOWN_OR_BROKEN_RULE: &str =
    "This page rule is unknown, or the plugin it belongs to cannot run right now.";

fn address(label: &str, text: &str) -> Result<Url, Refused> {
    let not_one = |_| Refused::from(format!("{label} must be an absolute HTTP or HTTPS URL."));
    let url = Url::parse(text).map_err(not_one)?;
    led_to(url.as_str(), &url).map_err(|failure| failure.in_a_crawl())
}

fn sitemap(text: &str, domain: &str) -> Result<Url, Refused> {
    let url = address("Sitemap URL", text)?;
    check_scope(&url, domain).map_err(|failure| failure.in_a_crawl())?;
    Ok(without_fragment(url))
}

/// The host of a project, whose domain may be written as an address.
fn host_of(domain: &str) -> Result<String, Refused> {
    let written = if domain.contains("://") {
        Cow::Borrowed(domain)
    } else {
        Cow::Owned(format!("https://{domain}"))
    };
    let url = address("Project domain", &written)?;
    Ok(url.host_str().unwrap_or_default().to_ascii_lowercase())
}
