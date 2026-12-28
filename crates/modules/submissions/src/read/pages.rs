// SPDX-License-Identifier: Apache-2.0
//! Reads a page of a destination's own site, and only there: a redirect to another site ends the read, so a recorded
//! address can never make the server fetch somewhere else. Every call is a GET.

use ever_pinler_destinations::listing::{ListingPage, PageState, read_page};
use ever_pinler_page_reader::one_page::{self, OnePage};
use ever_pinler_plugin_api::outbound::Outbound;

/// A page as it came back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReadPage {
    pub(crate) state: PageState,
    /// The address the page was read from, after any redirects on the same site.
    pub(crate) url: String,
    pub(crate) body: String,
    /// The `X-Robots-Tag` header of a found page.
    pub(crate) robots: Option<String>,
}

impl ReadPage {
    fn without_body(state: PageState, url: &str) -> Self {
        Self {
            state,
            url: url.to_owned(),
            body: String::new(),
            robots: None,
        }
    }
}

/// A page of the site, followed through redirects on the same site.
pub(crate) async fn document(outbound: &dyn Outbound, url: &str, site: &str) -> ReadPage {
    match one_page::read(outbound, url, site).await {
        OnePage::Found { url, body, robots } => ReadPage {
            state: PageState::Found,
            url,
            body,
            robots,
        },
        OnePage::Gone { url } => ReadPage::without_body(PageState::Gone, &url),
        OnePage::Unreadable => ReadPage::without_body(PageState::Unreadable, url),
    }
}

/// What a page of the site says of a product: whether it names one of the terms, and, when addresses are asked for,
/// its first link to them and whether search engines may index it.
pub(crate) async fn page(
    outbound: &dyn Outbound,
    url: &str,
    site: &str,
    terms: &[String],
    addresses: &[String],
) -> ListingPage {
    let read = document(outbound, url, site).await;
    if read.state != PageState::Found {
        return ListingPage::missing(read.state);
    }
    read_page(&read.body, read.robots.as_deref(), terms, addresses)
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::testing::recorded::Recorded;
    use serde_json::{Value, json};

    use super::page;

    /// The recording of the old page reader's tests.
    const RECORDED: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../tests/golden/extensions/old-listing-reader.json"
    ));

    /// The exchanges one old call had, as a file of the stand-in. The recorded origin stands for any.
    fn stand_in(exchanges: &Value) -> String {
        let exchanges = exchanges.as_array().cloned().unwrap_or_default();
        let written: Vec<Value> = exchanges
            .iter()
            .enumerate()
            .map(|(at, exchange)| {
                let url = exchange["request"]["url"].as_str().unwrap_or_default();
                let path = url.replace("<origin:1>", "");
                let request = json!({ "method": exchange["request"]["method"], "url": path });
                json!({ "name": format!("read {at}"), "request": request, "answer": exchange["answer"] })
            })
            .collect();
        json!({ "exchanges": written }).to_string()
    }

    fn texts(value: Option<&Value>) -> Vec<String> {
        let found = value.and_then(Value::as_array).cloned().unwrap_or_default();
        found
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    }

    #[tokio::test]
    async fn a_page_is_read_on_the_destinations_own_site_as_before() {
        let file: Value = serde_json::from_str(RECORDED).unwrap_or_default();
        let tests = file["tests"].as_array().cloned().unwrap_or_default();
        let calls = tests
            .iter()
            .flat_map(|test| test["calls"].as_array().cloned().unwrap_or_default());
        let pages: Vec<Value> = calls
            .filter(|call| call["fn"] == "ListingReader.prototype.page")
            .collect();
        assert!(
            pages.len() > 10,
            "the recording holds the reads of the old tests"
        );
        for call in pages {
            let outbound = Recorded::from_files(&[&stand_in(&call["exchanges"])]).refuse_unfitted();
            let input = &call["input"];
            let url = input[0].as_str().unwrap_or_default();
            let site = input[1].as_str().unwrap_or_default();
            let terms = texts(input.get(2));
            let addresses = texts(input.get(3));
            let read = page(&outbound, url, site, &terms, &addresses).await;
            assert_eq!(json!(read), call["output"], "{input}");
        }
    }
}
