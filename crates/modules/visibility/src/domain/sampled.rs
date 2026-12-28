// SPDX-License-Identifier: Apache-2.0
//! What is kept of an answer an engine gave to a sample: its text as it came, its searches in order, its sponsored
//! blocks and product cards, and one citation per page it links to, with the link as returned beside the clean one.
//! A link that carries the page it leads to is kept as that page; one that leads there by a redirect, once followed.
//! What the tables cannot hold is left out: a search with no words, a block without a title, a link that is no web
//! address.

use std::collections::{HashMap, HashSet};

use ever_pinler_answer_engine_api::EngineAnswer;
use ever_pinler_answer_text::keys::query_key;
use ever_pinler_answer_text::refusals::is_refusal;
use ever_pinler_host_rules::page_address;
use url::Url;

use crate::domain::wrapped::carried;

/// The longest search, title, price and link the tables hold, in characters.
const LONGEST_SEARCH: usize = 1_000;
const LONGEST_TITLE: usize = 500;
const LONGEST_PRICE: usize = 60;
const LONGEST_LINK: usize = 4_000;
const LONGEST_HOST: usize = 253;

/// How a sample ended when the engine answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    Answered,
    /// The engine marked its answer as a refusal, or, where it gives no mark, the answer only declines.
    Refused,
    /// The engine gave no text.
    Empty,
}

/// A search behind the answer, with its key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Search {
    pub(crate) query: String,
    pub(crate) key: String,
}

/// A sponsored block or a product card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Extra {
    pub(crate) product: bool,
    pub(crate) title: String,
    pub(crate) url: Option<String>,
    pub(crate) price: Option<String>,
}

/// A page the answer cites: the link as returned, the one address of its page, the key of that page and its site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Link {
    pub(crate) as_returned: String,
    pub(crate) url: String,
    pub(crate) page_key: String,
    pub(crate) domain: String,
    pub(crate) title: Option<String>,
}

/// What is kept beside the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Kept {
    pub(crate) outcome: Outcome,
    pub(crate) searches: Vec<Search>,
    pub(crate) extras: Vec<Extra>,
    pub(crate) links: Vec<Link>,
}

/// Reads an answer for the tables. The engine's own mark says whether it declined; without one, the text does.
pub(crate) fn kept(answer: &EngineAnswer) -> Kept {
    let declined = answer.refused.unwrap_or_else(|| is_refusal(&answer.text));
    let outcome = if declined {
        Outcome::Refused
    } else if answer.text.trim().is_empty() {
        Outcome::Empty
    } else {
        Outcome::Answered
    };
    let searches = answer
        .searches
        .queries
        .iter()
        .filter_map(|query| search(query))
        .collect();
    let sponsored = answer
        .sponsored
        .iter()
        .filter_map(|block| extra(false, &block.title, block.url.as_deref(), None));
    let products = answer.products.iter().filter_map(|card| {
        extra(
            true,
            &card.title,
            card.url.as_deref(),
            card.price.as_deref(),
        )
    });
    let mut cited = HashSet::new();
    let links = answer
        .links
        .iter()
        .filter_map(|link| kept_link(&link.url, link.title.as_deref()))
        .filter(|link| cited.insert(link.page_key.clone()))
        .collect();
    Kept {
        outcome,
        searches,
        extras: sponsored.chain(products).collect(),
        links,
    }
}

fn cut(text: &str, most: usize) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(most).collect())
}

fn search(query: &str) -> Option<Search> {
    let query = cut(query, LONGEST_SEARCH)?;
    let key: String = query_key(&query).chars().take(LONGEST_SEARCH).collect();
    if key.is_empty() {
        return None;
    }
    Some(Search { query, key })
}

fn extra(product: bool, title: &str, url: Option<&str>, price: Option<&str>) -> Option<Extra> {
    Some(Extra {
        product,
        title: cut(title, LONGEST_TITLE)?,
        url: url.filter(|url| is_web_link(url)).map(str::to_owned),
        price: price.and_then(|price| cut(price, LONGEST_PRICE)),
    })
}

impl Kept {
    /// The same, with each link a redirect led to another page kept as that page, by the link as returned. Two links
    /// that led to one page are one citation.
    pub(crate) fn led_to(mut self, led: &HashMap<String, String>) -> Self {
        let mut cited = HashSet::new();
        let links = std::mem::take(&mut self.links);
        self.links = links
            .into_iter()
            .map(|link| {
                let page = led.get(&link.as_returned);
                let moved = page
                    .and_then(|page| kept_link_to(&link.as_returned, page, link.title.as_deref()));
                moved.unwrap_or(link)
            })
            .filter(|link| cited.insert(link.page_key.clone()))
            .collect();
        self
    }
}

/// A link the tables take, as the page it carries where it wraps one.
fn kept_link(url: &str, title: Option<&str>) -> Option<Link> {
    let page = carried(url);
    kept_link_to(url, page.as_deref().unwrap_or(url), title)
}

/// A link as returned, with the one address of the page it leads to: no fragment, no sign-in and no campaign tags.
fn kept_link_to(url: &str, leads_to: &str, title: Option<&str>) -> Option<Link> {
    if !is_web_link(url) {
        return None;
    }
    let page = page_address(leads_to)?;
    if !is_domain(&page.host) || page.address.len() > LONGEST_LINK {
        return None;
    }
    let page_key = page_key(&page.address, &page.host)?;
    Some(Link {
        as_returned: url.to_owned(),
        url: page.address,
        page_key,
        domain: page.host,
        title: title.and_then(|title| cut(title, LONGEST_TITLE)),
    })
}

/// The key of a page: its address without the scheme and without `www.`, so that a page linked over `http`, with
/// `www.` or without it is one page.
pub(crate) fn page_key(address: &str, host: &str) -> Option<String> {
    let parsed = Url::parse(address).ok()?;
    let port = parsed
        .port()
        .map_or_else(String::new, |port| format!(":{port}"));
    let query = parsed
        .query()
        .filter(|query| !query.is_empty())
        .map_or_else(String::new, |query| format!("?{query}"));
    Some(format!("{host}{port}{}{query}", parsed.path()))
}

fn is_web_link(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let web = lower.starts_with("https://") || lower.starts_with("http://");
    web && url.len() <= LONGEST_LINK && !url.chars().any(char::is_whitespace)
}

/// A host the table takes: small letters, digits, dots and dashes, starting and ending with a letter or digit.
fn is_domain(host: &str) -> bool {
    let fits = |character: char| {
        character.is_ascii_lowercase()
            || character.is_ascii_digit()
            || character == '.'
            || character == '-'
    };
    let ends = |character: Option<char>| {
        character.is_some_and(|one| one.is_ascii_lowercase() || one.is_ascii_digit())
    };
    host.len() <= LONGEST_HOST
        && host.chars().all(fits)
        && ends(host.chars().next())
        && ends(host.chars().last())
}

#[cfg(test)]
mod tests {
    use ever_pinler_answer_engine_api::{
        Link as Linked, ProductCard, Searches, SearchesOffer, Sponsored,
    };

    use super::*;

    fn answer(text: &str) -> EngineAnswer {
        EngineAnswer::plain(text, SearchesOffer::Shown)
    }

    /// The links one engine returned, in a shape it is known for, and the citations kept of them.
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct CitedLinks {
        engine: String,
        shape: String,
        returned: Vec<String>,
        kept: Vec<Cited>,
    }

    #[derive(Debug, PartialEq, Eq, serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Cited {
        as_returned: String,
        url: String,
        page_key: String,
        domain: String,
    }

    #[test]
    fn the_links_of_five_engines_keep_one_citation_per_page() {
        let cases: Vec<CitedLinks> =
            serde_json::from_str(include_str!("../../fixtures/cited-links.json"))
                .expect("the cited links");
        assert_eq!(cases.len(), 5);
        for case in cases {
            let mut given = answer("See the sources.");
            given.links = case
                .returned
                .iter()
                .map(|url| Linked {
                    url: url.clone(),
                    title: None,
                })
                .collect();
            let citations: Vec<Cited> = kept(&given)
                .links
                .into_iter()
                .map(|link| Cited {
                    as_returned: link.as_returned,
                    url: link.url,
                    page_key: link.page_key,
                    domain: link.domain,
                })
                .collect();
            assert_eq!(citations, case.kept, "{}: {}", case.engine, case.shape);
        }
    }

    #[test]
    fn links_a_redirect_led_to_one_page_are_one_citation() {
        let mut given = answer("See the sources.");
        given.links = ["a", "b", "c"]
            .iter()
            .map(|id| Linked {
                url: format!("https://redirect.example.com/{id}"),
                title: Some("acme.example.com".to_owned()),
            })
            .collect();
        let led = HashMap::from([
            (
                "https://redirect.example.com/a".to_owned(),
                "https://acme.example.com/salons?utm_source=engine".to_owned(),
            ),
            (
                "https://redirect.example.com/b".to_owned(),
                "https://www.acme.example.com/salons/".to_owned(),
            ),
        ]);
        let links: Vec<(String, String)> = kept(&given)
            .led_to(&led)
            .links
            .into_iter()
            .map(|link| (link.as_returned, link.page_key))
            .collect();
        assert_eq!(
            links,
            [
                (
                    "https://redirect.example.com/a".to_owned(),
                    "acme.example.com/salons".to_owned()
                ),
                (
                    "https://redirect.example.com/c".to_owned(),
                    "redirect.example.com/c".to_owned()
                ),
            ],
            "a link that was not followed stays as returned"
        );
    }

    #[test]
    fn an_answer_is_answered_refused_or_empty() {
        assert_eq!(
            kept(&answer("Acme is a fine choice.")).outcome,
            Outcome::Answered
        );
        assert_eq!(kept(&answer(" \n ")).outcome, Outcome::Empty);
        let mut refused = answer("I cannot help with that.");
        refused.refused = Some(true);
        assert_eq!(kept(&refused).outcome, Outcome::Refused);
        refused.refused = None;
        assert_eq!(
            kept(&refused).outcome,
            Outcome::Refused,
            "the text declines"
        );
        refused.refused = Some(false);
        assert_eq!(
            kept(&refused).outcome,
            Outcome::Answered,
            "the engine's mark wins over the text"
        );
    }

    #[test]
    fn what_the_tables_cannot_hold_is_left_out() {
        let mut full = answer("See the list.");
        full.searches =
            Searches::shown(&["best salon booking app", "  ", "?!", "Salon Booking APP"]);
        full.links = vec![
            Linked {
                url: "https://www.Reviews.example.com/top?utm_source=x".to_owned(),
                title: Some(" Top apps ".to_owned()),
            },
            Linked {
                url: "https://reviews.example.com/top".to_owned(),
                title: None,
            },
            Linked {
                url: "ftp://files.example.com/list".to_owned(),
                title: None,
            },
            Linked {
                url: "https://bad host.example.com/".to_owned(),
                title: None,
            },
            Linked {
                url: "http://[::1]/local".to_owned(),
                title: None,
            },
        ];
        full.sponsored = vec![
            Sponsored {
                title: "Cedar Salon Suite".to_owned(),
                url: Some("https://cedar.example.com/offer".to_owned()),
                text: None,
            },
            Sponsored {
                title: " ".to_owned(),
                url: None,
                text: Some("no title".to_owned()),
            },
        ];
        full.products = vec![ProductCard {
            title: "Booking kit".to_owned(),
            url: Some("not a link".to_owned()),
            price: Some("19.99 EUR".to_owned()),
            seller: Some("Shop".to_owned()),
        }];
        let read = kept(&full);
        let keys: Vec<&str> = read.searches.iter().map(|one| one.key.as_str()).collect();
        assert_eq!(keys, ["best salon booking app", "salon booking app"]);
        let links: Vec<(&str, &str, &str, &str)> = read
            .links
            .iter()
            .map(|one| {
                (
                    one.as_returned.as_str(),
                    one.url.as_str(),
                    one.page_key.as_str(),
                    one.domain.as_str(),
                )
            })
            .collect();
        assert_eq!(
            links,
            [(
                "https://www.Reviews.example.com/top?utm_source=x",
                "https://www.reviews.example.com/top",
                "reviews.example.com/top",
                "reviews.example.com"
            )],
            "one citation per page, the first link to it as returned"
        );
        assert_eq!(read.links[0].title.as_deref(), Some("Top apps"));
        let extras: Vec<(bool, &str, Option<&str>)> = read
            .extras
            .iter()
            .map(|one| (one.product, one.title.as_str(), one.url.as_deref()))
            .collect();
        assert_eq!(
            extras,
            [
                (
                    false,
                    "Cedar Salon Suite",
                    Some("https://cedar.example.com/offer")
                ),
                (true, "Booking kit", None),
            ]
        );
        assert_eq!(read.extras[1].price.as_deref(), Some("19.99 EUR"));
    }
}
