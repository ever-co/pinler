// SPDX-License-Identifier: Apache-2.0
//! What the checks take from the robots file and the sitemaps of a site where no recorded case shows it. The old
//! readers answered each of these the same.

use std::collections::HashMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_page_checks::{Breadth, target};

use crate::web::{Body, Headers, Route, Web};

fn answer(kind: &str, body: Body) -> Route {
    Route::Answers {
        status: 200,
        headers: Headers::Pairs(vec![("content-type".into(), kind.into())]),
        body,
        delay_ms: 0,
    }
}

fn html(body: &str) -> Route {
    answer("text/html", Body::Text(body.to_owned()))
}

/// What the outline of a page says when this is the robots file of its site.
fn outline_under(robots: &str, page: &str) -> Result<(), String> {
    let page = format!("https://example.com{page}");
    let robots = answer("text/plain", Body::Text(robots.to_owned()));
    let web = Web::of(HashMap::from([
        ("https://example.com/robots.txt".to_owned(), robots),
        (page.clone(), html("<h1>Private</h1>")),
    ]));
    let start = target(&page).expect("an address");
    let outline = web.run(async |checks| checks.outline(&start).await);
    outline.map(drop).map_err(|refused| refused.to_string())
}

#[test]
fn a_page_is_read_by_the_rules_the_robots_tool_shows() {
    let is_open = |robots: &str, page: &str| outline_under(robots, page).is_ok();
    let shared = "User-agent: EverPinler\nCrawl-delay: 2\nUser-agent: *\nDisallow: /private";
    assert!(!is_open(shared, "/private"), "a delay ends no group");
    let long = "User-agent: *\nAllow: /caf%C3%A9\nDisallow: /café/";
    assert!(
        !is_open(long, "/caf%C3%A9/menu"),
        "lengths are compared in one form"
    );
    let long = "User-agent: *\nDisallow: /caf%C3%A9\nAllow: /café/";
    assert!(is_open(long, "/caf%C3%A9/menu"));
}

#[test]
fn a_delay_is_waited_for_up_to_five_seconds() {
    let asked = |delay: &str| {
        let robots = format!("User-agent: *\nCrawl-delay: {delay}");
        outline_under(&robots, "/")
    };
    let sentence = "This site requests a crawl delay beyond the interactive scan budget.";
    for fitting in ["0", "2.5", "5", "soon"] {
        assert_eq!(asked(fitting), Ok(()), "{fitting}");
    }
    for long in ["5.1", "100000", &"9".repeat(400)] {
        assert_eq!(asked(long), Err(sentence.to_owned()), "{long}");
    }
}

#[test]
fn a_letter_in_another_encoding_spoils_no_sitemap() {
    let mut list = b"<urlset><url><loc>https://example.com/a</loc><name>Caf".to_vec();
    list.push(0xe9);
    list.extend(b"</name></url></urlset>");
    let base64 = STANDARD.encode(list);
    let address = "https://example.com/sitemap.xml";
    let list = answer("application/xml", Body::Bytes { base64 });
    let web = Web::of(HashMap::from([(address.to_owned(), list)]));
    let start = target(address).expect("an address");
    let found = web.run(async |checks| checks.sitemap_urls(&start).await);
    assert_eq!(found.expect("a sitemap").urls, ["https://example.com/a"]);
}

/// `/home` leads back to the first page, which is then read a second time.
#[test]
fn a_link_names_each_page_it_is_on_once() {
    let start = html("<a href=/about>About</a><a href=/home>Home</a><a href=/x>X</a>");
    let home = Route::Answers {
        status: 301,
        headers: Headers::Pairs(vec![("location".into(), "/".into())]),
        body: Body::Text(String::new()),
        delay_ms: 0,
    };
    let web = Web::of(HashMap::from([
        ("https://example.com/".to_owned(), start),
        (
            "https://example.com/about".to_owned(),
            html("<a href=/x>X</a>"),
        ),
        ("https://example.com/home".to_owned(), home),
    ]));
    let first = target("example.com").expect("an address");
    let checked = web.run(async |checks| checks.broken_links(&first, Breadth::Site, 10).await);
    let links = checked.expect("links").links;
    let x = links
        .iter()
        .find(|link| link.url.ends_with("/x"))
        .expect("x");
    assert_eq!(
        x.found_on,
        ["https://example.com/", "https://example.com/about"]
    );
}
