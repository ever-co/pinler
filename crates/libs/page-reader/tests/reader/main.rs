// SPDX-License-Identifier: Apache-2.0
//! The reader over made-up sites: what the old crawler answered for each of them, and its limits.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

mod limits;
mod one_page;
mod robots;
mod sitemaps;
mod tree;

use std::sync::Arc;
use std::time::Duration;

use ever_pinler_page_reader::{Limits, Reader, Waits};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use serde_json::{Value, json};
use url::Url;

const DOMAIN: &str = "shop.example.test";

/// Enough for every site here.
const PLENTY: Limits = Limits {
    time: Duration::from_secs(90),
    requests: 125,
    bytes: 24_000_000,
};

/// An answer of a site. The headers are names with their values.
fn answer(status: u16, headers: &Value, text: &str) -> Value {
    json!({ "status": status, "headers": headers, "text": text })
}

fn page(text: &str) -> Value {
    answer(200, &json!({ "content-type": "text/html" }), text)
}

fn led_to(place: &str) -> Value {
    answer(302, &json!({ "location": place }), "")
}

fn at(path: &str) -> Url {
    Url::parse(&format!("https://{DOMAIN}{path}")).expect("an address")
}

/// A site with these answers by their address. Every other address of it has a small page, but no robots file.
fn site(answers: &[(&str, Value)]) -> Arc<Recorded> {
    let mut exchanges: Vec<Value> = answers
        .iter()
        .map(|(path, answer)| {
            let url = if path.starts_with('/') {
                at(path).to_string()
            } else {
                (*path).to_owned()
            };
            json!({ "name": path, "request": { "url": url }, "answer": answer })
        })
        .collect();
    let robots = at("/robots.txt").to_string();
    exchanges.push(json!({
        "name": "no robots file",
        "request": { "url": robots },
        "answer": answer(404, &json!({}), ""),
    }));
    exchanges.push(json!({
        "name": "any page",
        "request": { "url": format!("https://{DOMAIN}/*") },
        "answer": page("<title>Page</title><h1>Page</h1>"),
    }));
    let file = json!({ "exchanges": exchanges }).to_string();
    Arc::new(Recorded::from_files(&[&file]))
}

fn reader(web: &Arc<Recorded>) -> Reader {
    Reader::new(web.clone(), Arc::new(Waits::from_now()))
}

/// The addresses that were asked, in their order.
fn asked(web: &Recorded) -> Vec<String> {
    let asked = web.asked().into_iter();
    asked.map(|request| request.url.to_string()).collect()
}
