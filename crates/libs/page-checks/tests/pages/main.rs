// SPDX-License-Identifier: Apache-2.0
//! The page checks answer what the old functions answered on the same made-up web.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops where it fails"
)]

mod files;
mod limits;
mod web;

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use ever_pinler_golden_cases::{
    Cases, GoldenError, cases, check_refusals, json_digest, with_digests,
};
use ever_pinler_page_checks::{Breadth, Checks, Refused, target};
use ever_pinler_robots_report::report;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use web::{Route, Web};

/// The pages of a site when nobody says how many.
const USUAL_PAGES: usize = 10;
/// A case file holds only the digest of a list whose text is longer.
const LONGEST_LIST: usize = 20_000;

/// A check of the old code: an address as somebody typed it, and what else it takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Check {
    Outline,
    SitemapUrls,
    Canonical,
    RobotsFile,
    RobotsReport,
    BrokenLinks,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Options {
    scope: String,
    paths: Vec<String>,
    crawlers: Vec<String>,
}

impl Options {
    fn of(input: &Value) -> Self {
        let options = input[1].is_object().then(|| input[1].clone());
        options.map_or_else(Self::default, |options| {
            serde_json::from_value(options).expect("options")
        })
    }
}

/// How many pages a case reads. What is no whole number was refused as a number out of range is.
fn pages(input: &Value) -> usize {
    let Some(pages) = input[1].get("maxPages") else {
        return USUAL_PAGES;
    };
    let pages = pages.as_u64().unwrap_or_default();
    usize::try_from(pages).expect("a number of pages")
}

impl Check {
    async fn run(self, checks: Checks, input: Value) -> Result<Value, Refused> {
        let start = target(input[0].as_str().expect("an address"))?;
        let options = Options::of(&input);
        let answer = match self {
            Self::Outline => {
                let outline = checks.outline(&start).await?;
                shortened(&outline, "headings", &outline.headings)
            }
            Self::SitemapUrls => {
                let found = checks.sitemap_urls(&start).await?;
                shortened(&found, "urls", &found.urls)
            }
            Self::Canonical => written(&checks.canonical(&start).await?),
            Self::RobotsFile => {
                let file = checks.robots_file(&start).await?;
                json!({ "source": file.source, "status": file.status, "text": file.text })
            }
            Self::RobotsReport => {
                let file = checks.robots_file(&start).await?;
                let report = report(&file.text, &options.paths, &options.crawlers);
                let mut answer = written(&report.expect("a report"));
                answer["source"] = file.source.into();
                answer
            }
            Self::BrokenLinks => {
                let breadth = match options.scope.as_str() {
                    "site" => Breadth::Site,
                    _ => Breadth::Page,
                };
                let checked = checks.broken_links(&start, breadth, pages(&input)).await?;
                shortened(&checked, "links", &checked.links)
            }
        };
        Ok(with_digests(answer))
    }

    fn answer(self, web: &Arc<Web>, input: Value) -> Result<Value, Refused> {
        web.run(async |checks| self.run(checks, input).await)
    }
}

fn written(answer: &impl Serialize) -> Value {
    serde_json::to_value(answer).expect("an answer")
}

/// An answer whose longest list is a digest when the case files hold one.
fn shortened(answer: &impl Serialize, name: &str, list: &impl Serialize) -> Value {
    let mut answer = written(answer);
    let list = serde_json::to_string(list).expect("a list");
    if list.encode_utf16().count() > LONGEST_LIST {
        answer[name] = json_digest(&list);
    }
    answer
}

#[derive(Deserialize)]
struct Recorded {
    cases: Vec<Requests>,
}

#[derive(Deserialize)]
struct Requests {
    name: String,
    input: Value,
    asked: Vec<String>,
}

/// Compares every answer, then every request a case sent. The old reader wrote down an address before it refused to ask
/// it, so the cases that did so are named with how many such addresses they hold.
fn compare(check: Check, cases: Cases<'_>, refused: &[(&str, usize)]) -> Result<(), GoldenError> {
    let web = Web::recorded();
    let asked = RefCell::new(HashMap::new());
    check_refusals(cases, |input: Value| {
        let written = input.to_string();
        let answer = check.answer(&web, input);
        asked.borrow_mut().insert(written, web.asked());
        answer
    })?;
    let asked = asked.into_inner();
    let recorded: Recorded = serde_json::from_str(cases.text).expect("the requests");
    for case in recorded.cases {
        let now = &asked[&case.input.to_string()];
        let mut unsent = case.asked.clone();
        for request in now {
            let place = unsent.iter().position(|old| old == request);
            let place = place.unwrap_or_else(|| panic!("{}: {request} is new", case.name));
            unsent.remove(place);
        }
        let known = refused.iter().find(|(name, _)| *name == case.name);
        let known = known.map_or(0, |(_, count)| *count);
        assert_eq!(unsent.len(), known, "{}: not sent: {unsent:?}", case.name);
    }
    Ok(())
}

#[test]
fn outlines() -> Result<(), GoldenError> {
    let cases = cases!("public-tools/pages-outline");
    // The old check showed the raw words of the name server here.
    let raw = "getaddrinfo EAI_FAIL failing-name.example";
    let sentence = "The host name could not be resolved right now. Try again in a minute.";
    assert!(cases.text.contains(raw));
    let text = cases.text.replace(raw, sentence);
    // The old check had no words for a connection that ends without an answer. The new one cannot tell it from one that
    // is reset, and says the same.
    let (without_words, with_words) = (
        "The address could not be fetched.",
        "The site closed the connection.",
    );
    assert_eq!(text.matches(without_words).count(), 1);
    let text = &text.replace(without_words, with_words);
    compare(Check::Outline, Cases { text, ..cases }, &[])
}

#[test]
fn sitemap_addresses() -> Result<(), GoldenError> {
    let cases = cases!("public-tools/pages-sitemaps");
    // The old check showed the raw words of its client here.
    let raw = "No sitemap could be read: fetch failed";
    let sentence = "No sitemap could be read: The site closed the connection.";
    assert!(cases.text.contains(raw));
    let text = &cases.text.replace(raw, sentence);
    compare(Check::SitemapUrls, Cases { text, ..cases }, &[])
}

#[test]
fn canonicals() -> Result<(), GoldenError> {
    let cases = cases!("public-tools/pages-canonical");
    compare(Check::Canonical, cases, &[])
}

#[test]
fn robots_files() -> Result<(), GoldenError> {
    let cases = cases!("public-tools/pages-robots-file");
    compare(Check::RobotsFile, cases, &[("a site on another port", 1)])
}

#[test]
fn robots_files_of_a_site_with_their_report() -> Result<(), GoldenError> {
    let cases = cases!("public-tools/pages-robots-site");
    compare(Check::RobotsReport, cases, &[])
}

#[test]
fn broken_links() -> Result<(), GoldenError> {
    let cases = cases!("public-tools/pages-broken-links");
    // The requests run out while eight links are under way. In the old code all eight had taken their third redirect by
    // then. Here the eighth is still about to take it, so it counts two. Nothing else in the list differs.
    let all_took_three = "9ba45556d7a7bd2fb9f880f1e13b1a595eec2915a5205754ae45cb40c4ae3939";
    let the_last_took_two = "e66e6a29ecddf6fc9b9c45b7f75a4d9c664189c98541eb9ad5124f936a2b1f2d";
    assert!(cases.text.contains(all_took_three));
    let text = &cases.text.replace(all_took_three, the_last_took_two);
    let other_port = ("every kind of link on one page", 1);
    compare(Check::BrokenLinks, Cases { text, ..cases }, &[other_port])
}

#[derive(Deserialize)]
struct OldTests {
    calls: Vec<Value>,
}

#[derive(Deserialize)]
struct OldAnswer {
    url: String,
    /// None: the name of the site has no address.
    answer: Option<Route>,
}

/// Every call the old tests of a check made, each on the made-up web of its own test.
fn compare_old_tests(check: Check, function: &str) -> Result<(), GoldenError> {
    let Cases { file, text } = cases!("public-tools/pages-old-tests");
    let old: OldTests = serde_json::from_str(text).expect("calls");
    // The calls without a web of their own used the real client. The tests of that client hold them.
    let calls = old.calls.into_iter();
    let calls = calls.filter(|call| call["call"] == function && !call["web"].is_null());
    let calls: Vec<Value> = calls.collect();
    assert!(!calls.is_empty(), "{function} has no call");
    for call in calls {
        let web: Vec<OldAnswer> = serde_json::from_value(call["web"].clone()).expect("a web");
        let routes = web.into_iter().map(|page| {
            let answer = page.answer.unwrap_or(Route::Fails {
                failure: "name not found".into(),
            });
            (page.url, answer)
        });
        let web = Web::of(routes.collect());
        let text = &json!({ "cases": [call] }).to_string();
        check_refusals(Cases { file, text }, |input| check.answer(&web, input))?;
    }
    Ok(())
}

#[test]
fn the_calls_of_the_old_tests() -> Result<(), GoldenError> {
    compare_old_tests(Check::Outline, "pageOutline")?;
    compare_old_tests(Check::SitemapUrls, "sitemapUrls")?;
    compare_old_tests(Check::Canonical, "canonicalCheck")?;
    compare_old_tests(Check::BrokenLinks, "brokenLinks")
}
