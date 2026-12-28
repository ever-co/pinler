// SPDX-License-Identifier: Apache-2.0
//! The checks of an address, over a made-up web.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::http::StatusCode;
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Outbound, OutboundError, Reason, Redirects,
};
use serde_json::{Value, json};
use url::Host;

use super::{Server, header_of};

/// A web of a few pages, each with its kind and its text. The text of the kind `moved` is where it leads. An address
/// without a page is missing, and an address of a private network is refused as the guarded client refuses it.
#[derive(Default)]
struct MadeUpWeb {
    pages: HashMap<&'static str, (&'static str, &'static str)>,
    asked: Mutex<Vec<HttpRequest>>,
}

#[async_trait]
impl Outbound for MadeUpWeb {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        self.asked.lock().expect("a list").push(request.clone());
        if matches!(request.url.host(), Some(Host::Ipv4(address)) if address.is_private()) {
            let log = "a private address";
            return Err(OutboundError::new(Reason::AddressNotPublic, log));
        }
        let page = self.pages.get(request.url.as_str());
        let (status, (kind, body)) = match page {
            None => (404, ("text/plain", "")),
            Some(page @ ("moved", _)) => (302, *page),
            Some(page) => (200, *page),
        };
        let header = if status == 302 {
            ("location".into(), body.into())
        } else {
            ("content-type".into(), kind.into())
        };
        Ok(HttpStream {
            status,
            url: request.url,
            headers: vec![header],
            body: Box::new(Whole(Some(body.into()))),
        })
    }

    async fn text_records(&self, _name: &str) -> Result<Vec<String>, OutboundError> {
        Err(OutboundError::new(Reason::Other, "nobody asks for them"))
    }
}

struct Whole(Option<Vec<u8>>);

#[async_trait]
impl BodyReader for Whole {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(self.0.take())
    }
}

const HOME: &str = r#"<html><head><title>Salon</title><link rel="canonical" href="https://example.com/"></head>
    <body><h1>Salon</h1><a href="/prices">Prices</a> <a href="/gone">Gone</a></body></html>"#;

fn a_site() -> Arc<MadeUpWeb> {
    let list = "<urlset><url><loc>https://example.com/prices</loc></url></urlset>";
    let pages = [
        ("https://example.com/", ("text/html", HOME)),
        (
            "https://example.com/prices",
            ("text/html", "<h1>Prices</h1>"),
        ),
        ("https://example.com/sitemap.xml", ("application/xml", list)),
        (
            "https://example.com/inside",
            ("moved", "http://10.0.0.8/admin"),
        ),
        (
            "https://rules.example/robots.txt",
            ("text/plain", "User-agent: *\nDisallow: /cart"),
        ),
    ];
    Arc::new(MadeUpWeb {
        pages: pages.into(),
        asked: Mutex::default(),
    })
}

#[tokio::test]
async fn each_check_reads_the_site_a_caller_names() {
    let server = Server::with_web(a_site()).await;
    let outline = server.get("/outline?url=%20example.com%20").await;
    assert_eq!(outline.status, StatusCode::OK, "{}", outline.body);
    assert_eq!(outline.body["finalUrl"], "https://example.com/");
    assert_eq!(outline.body["headings"][0]["text"], "Salon");

    let urls = server.get("/sitemap-urls?url=example.com").await;
    assert_eq!(urls.body["urls"], json!(["https://example.com/prices"]));
    assert_eq!(urls.body["source"], "conventional");

    let canonical = server.get("/canonical?url=example.com").await;
    assert_eq!(canonical.body["findings"][0]["code"], "self");

    let page = server.get("/broken-links?url=example.com").await;
    let limits = json!({ "links": 150, "pages": 1, "pagesLimited": false });
    assert_eq!(
        (&page.body["scope"], &page.body["limits"]),
        (&json!("page"), &limits)
    );
    assert_eq!(page.body["summary"]["broken"], 1);

    let site = server.get("/broken-links?url=example.com&scope=site").await;
    let limits = json!({ "links": 200, "pages": 10, "pagesLimited": false });
    assert_eq!(
        (&site.body["scope"], &site.body["limits"]),
        (&json!("site"), &limits)
    );
    assert_eq!(site.body["pages"].as_array().map(Vec::len), Some(3));
}

#[tokio::test]
async fn a_robots_file_comes_from_the_caller_or_from_the_site() {
    let server = Server::with_web(a_site()).await;
    let text = "User-agent: *\nDisallow: /cart";
    let options = |source: Value| {
        let mut body = json!({ "paths": ["/cart"], "crawlers": ["Slotbot"] });
        body.as_object_mut()
            .expect("a body")
            .extend(source.as_object().expect("a source").clone());
        body
    };
    let sent = server
        .post("/robots-txt", options(json!({ "text": text })))
        .await;
    let live = server
        .post("/robots-txt", options(json!({ "url": "rules.example/a" })))
        .await;
    assert_eq!((sent.status, live.status), (StatusCode::OK, StatusCode::OK));
    assert_eq!(sent.body["source"], Value::Null);
    assert_eq!(live.body["source"], "https://rules.example/robots.txt");
    for answer in [&sent, &live] {
        assert_eq!(answer.body["text"], text);
        assert_eq!(answer.body["matrix"][0]["results"][0]["allowed"], false);
    }

    let empty = server.post("/robots-txt", json!({ "text": "" })).await;
    assert_eq!(empty.status, StatusCode::OK, "an empty file is a file");
    for neither_or_both in [json!({}), json!({ "text": "x", "url": "example.com" })] {
        let refused = server.post("/robots-txt", neither_or_both).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST);
        assert_eq!(refused.body["message"], crate::http::pages::TEXT_OR_ADDRESS);
    }
}

#[tokio::test]
async fn what_a_robots_file_is_tested_with_has_its_sizes() {
    let server = Server::with_web(a_site()).await;
    let status = async |body: Value| server.post("/robots-txt", body).await.status;
    let with = |name: &str, value: Value| json!({ "text": "", name: value });
    let long = |count: usize| "é".repeat(count);
    for fitting in [
        json!({ "text": long(512_000) }),
        with("paths", json!(vec![long(2048); 20])),
        with("crawlers", json!(vec![long(80); 20])),
        with("paths", json!([""])),
    ] {
        assert_eq!(status(fitting).await, StatusCode::OK);
    }
    for wrong in [
        json!({ "text": long(512_001) }),
        json!({ "url": "" }),
        json!({ "url": long(2049) }),
        with("paths", json!(vec!["/"; 21])),
        with("paths", json!([long(2049)])),
        with("crawlers", json!(vec!["a"; 21])),
        with("crawlers", json!([long(81)])),
        with("crawlers", json!([""])),
        with("more", json!(1)),
    ] {
        assert_eq!(status(wrong).await, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn the_parameters_have_their_rules() {
    let server = Server::with_web(a_site()).await;
    let ask = async |query: &str| server.get(&format!("/broken-links{query}")).await;
    for fitting in ["&pages=1", "&pages=10", "&scope=page&pages=3"] {
        let answer = ask(&format!("?url=example.com{fitting}")).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    }
    let long = format!("?url={}", "a".repeat(2049));
    for wrong in [
        "",
        "?url=",
        "?url=%20%20",
        &long,
        "?url=example.com&pages=0",
        "?url=example.com&pages=11",
        "?url=example.com&pages=010",
        "?url=example.com&pages=1.5",
        "?url=example.com&pages=all",
        "?url=example.com&scope=all",
    ] {
        let answer = ask(wrong).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{wrong}");
    }
}

#[tokio::test]
async fn an_address_that_cannot_be_read_is_refused_in_words() {
    let server = Server::with_web(a_site()).await;
    let refusals = [
        (
            "not%20a%20site",
            "Enter a public web address that starts with http:// or https://.",
        ),
        (
            "http://10.0.0.8/",
            "The site must resolve exclusively to public internet addresses.",
        ),
        (
            "example.com:8443",
            "Only public web pages on ports 80 and 443 can be checked.",
        ),
        (
            "example.com/inside",
            "The site must resolve exclusively to public internet addresses.",
        ),
        ("example.com/gone", "The page returned HTTP 404."),
    ];
    for (address, sentence) in refusals {
        let answer = server.get(&format!("/outline?url={address}")).await;
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY, "{address}");
        assert_eq!(answer.body["message"], sentence);
        assert_eq!(answer.body["statusCode"], 422);
    }
}

#[tokio::test]
async fn an_address_nobody_can_read_counts_nowhere_and_a_failed_check_counts() {
    let server = Server::with_web(a_site()).await;
    let ask = async |address: &str| server.get(&format!("/outline?url={address}")).await;
    for _ in 0..31 {
        let answer = ask("localhost").await;
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    for _ in 0..30 {
        let answer = ask("http://10.0.0.8/").await;
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let refused = ask("example.com").await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(header_of(&refused, "retry-after"), "600");
    let still_wrong = ask("localhost").await;
    assert_eq!(still_wrong.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn a_site_is_checked_three_times_in_an_hour() {
    let server = Server::with_web(a_site()).await;
    let site = async || {
        server
            .get("/broken-links?url=example.com&scope=site&pages=1")
            .await
    };
    for _ in 0..3 {
        assert_eq!(site().await.status, StatusCode::OK);
    }
    let refused = site().await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(header_of(&refused, "retry-after"), "3600");
    let sentence = "You have run 3 of these checks in an hour.";
    assert_eq!(refused.body["message"], sentence);
    let page = server.get("/broken-links?url=example.com").await;
    assert_eq!(page.status, StatusCode::OK, "a page has a limit of its own");
}

#[tokio::test]
async fn every_request_goes_through_the_guard_of_the_free_tools() {
    let web = a_site();
    let server = Server::with_web(web.clone()).await;
    server.get("/broken-links?url=example.com&scope=site").await;
    let asked = web.asked.lock().expect("a list");
    assert!(asked.len() > 4);
    for request in asked.iter() {
        let options = &request.options;
        assert_eq!(
            options.redirects,
            Redirects::Return,
            "each redirect is checked again"
        );
        assert!(options.web_ports_only && !options.private_network);
        let gate = options.lookup_gate.as_ref().expect("a queue of its own");
        assert_eq!((gate.name.as_str(), gate.places), ("public-tools", 2));
        let named = request
            .headers
            .iter()
            .find(|(name, _)| name == "user-agent");
        assert_eq!(
            named.map(|(_, agent)| agent.as_str()),
            Some("EverPinler/0.1")
        );
    }
}

#[tokio::test]
async fn a_robots_file_made_to_keep_the_server_busy_is_refused() {
    let server = Server::with(&[]).await;
    let text = format!("User-agent: *\n{}", "Allow:*ab\n".repeat(50_000));
    let long = format!("/{}", "é".repeat(2000));
    let asked = json!({ "text": text, "paths": vec![long; 20] });
    let refused = server.post("/robots-txt", asked).await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    let sentence = "This robots.txt has too many rules to test all these paths at once. Send fewer or shorter paths.";
    assert_eq!(refused.body["message"], sentence);
}

#[tokio::test]
async fn a_caller_at_the_limit_makes_the_server_ask_nobody() {
    let web = a_site();
    let server = Server::with_web(web.clone()).await;
    let asked = || web.asked.lock().expect("a list").len();
    for _ in 0..30 {
        let answer = server.get("/outline?url=example.com").await;
        assert_eq!(answer.status, StatusCode::OK);
    }
    let before = asked();
    for path in ["/outline", "/sitemap-urls", "/canonical", "/broken-links"] {
        let refused = server.get(&format!("{path}?url=example.com")).await;
        assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS, "{path}");
    }
    let refused = server
        .post("/robots-txt", json!({ "url": "example.com" }))
        .await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(asked(), before);
}
