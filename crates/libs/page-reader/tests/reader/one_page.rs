// SPDX-License-Identifier: Apache-2.0
//! A single page on record: what the old reader of listings made of every page it was tested with, and what it asked.

use ever_pinler_page_reader::one_page::{self, OnePage};
use ever_pinler_plugin_api::outbound::Redirects;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use serde_json::{Value, json};

use crate::{answer, asked, led_to, page};

const RECORDED: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../tests/golden/extensions/old-listing-reader.json"
));

const SITE: &str = "https://directory.example.com";

/// The site with these answers by their path. Every other address is refused.
fn site(answers: &[(&str, Value)]) -> Recorded {
    let exchanges = answers.iter().map(|(path, answer)| {
        let request = json!({ "method": "GET", "url": format!("{SITE}{path}") });
        json!({ "name": path, "request": request, "answer": answer })
    });
    let exchanges: Vec<Value> = exchanges.collect();
    let file = json!({ "exchanges": exchanges }).to_string();
    Recorded::from_files(&[&file]).refuse_unfitted()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

const fn word(page: &OnePage) -> &'static str {
    match page {
        OnePage::Found { .. } => "found",
        OnePage::Gone { .. } => "gone",
        OnePage::Unreadable => "unreadable",
    }
}

#[tokio::test]
async fn every_recorded_page_reads_as_before() {
    let file: Value = serde_json::from_str(RECORDED).expect("the recording");
    let calls = list(&file["tests"])
        .iter()
        .flat_map(|test| list(&test["calls"]));
    let reads = calls.filter(|call| call["fn"] == "ListingReader.prototype.page");
    let mut seen = 0;
    for call in reads {
        let exchanges = list(&call["exchanges"]);
        let paths: Vec<String> = exchanges
            .iter()
            .map(|one| text(&one["request"]["url"]).replace("<origin:1>", ""))
            .collect();
        let answers = paths.iter().map(String::as_str);
        let answers: Vec<(&str, Value)> = answers
            .zip(exchanges.iter().map(|one| one["answer"].clone()))
            .collect();
        let web = site(&answers);
        let read = one_page::read(&web, text(&call["input"][0]), text(&call["input"][1])).await;
        assert_eq!(word(&read), call["output"]["state"], "{}", call["input"]);
        seen += 1;
    }
    assert_eq!(seen, 17);
}

#[tokio::test]
async fn a_page_that_moved_on_its_site_tells_where_it_is_and_every_request_has_its_limits() {
    let headers = json!({ "content-type": "text/html", "x-robots-tag": "noindex" });
    let web = site(&[
        ("/old", led_to("/new")),
        ("/new", answer(200, &headers, "<title>Listing</title>")),
    ]);
    let read = one_page::read(&web, &format!("{SITE}/old"), SITE).await;
    let expected = OnePage::Found {
        url: format!("{SITE}/new"),
        body: "<title>Listing</title>".to_owned(),
        robots: Some("noindex".to_owned()),
    };
    assert_eq!(read, expected);
    let requests = web.asked();
    assert_eq!(requests.len(), 2);
    for request in requests {
        let options = &request.options;
        assert_eq!(options.timeout_ms, 12_000);
        assert_eq!(options.max_bytes, 2_000_000);
        assert_eq!(options.redirects, Redirects::Return);
        assert!(options.web_ports_only);
    }
}

#[tokio::test]
async fn an_address_that_is_not_on_the_site_is_never_asked() {
    let web = site(&[
        ("/away", led_to("https://elsewhere.example.org/")),
        ("/down", led_to("http://directory.example.com/new")),
        ("/new", page("<title>Listing</title>")),
    ]);
    let elsewhere = "https://elsewhere.example.org/tools";
    let unsafe_one = "http://directory.example.com/new";
    for address in [elsewhere, unsafe_one, "no address", ""] {
        let read = one_page::read(&web, address, SITE).await;
        assert_eq!(read, OnePage::Unreadable, "{address}");
    }
    let leading_away = ["/away", "/down"].map(|path| format!("{SITE}{path}"));
    for address in &leading_away {
        let read = one_page::read(&web, address, SITE).await;
        assert_eq!(read, OnePage::Unreadable, "{address}");
    }
    assert_eq!(asked(&web), leading_away);
}
