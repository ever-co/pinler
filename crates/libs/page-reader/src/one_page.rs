// SPDX-License-Identifier: Apache-2.0
//! Reads one page whose address is on record, such as a listing or an article, from its own site and only there: a
//! redirect to another site ends the read, so a recorded address can never make the server fetch somewhere else. Every
//! call is a GET.
//!
//! This is no crawl. One page is read because a person or a check names it, so its robots file is not asked.

use ever_pinler_host_rules::site::on_site;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpAnswer, HttpRequest, Outbound, Redirects};
use url::Url;

/// The most redirects a read follows.
const MOST_REDIRECTS: usize = 3;
/// The longest wait for an answer.
const TIMEOUT_MS: u64 = 12_000;
/// The largest page that is read.
const LARGEST_PAGE: u64 = 2_000_000;

/// What became of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OnePage {
    /// It answered.
    Found {
        /// The address it was read from, after any redirects on the same site.
        url: String,
        /// Its source.
        body: String,
        /// Its `X-Robots-Tag` header.
        robots: Option<String>,
    },
    /// The site says there is no such page any more.
    Gone {
        /// The address that said so.
        url: String,
    },
    /// It did not answer, leads to another site, or is no `https` address.
    Unreadable,
}

fn options() -> CallOptions {
    CallOptions {
        timeout_ms: TIMEOUT_MS,
        max_bytes: LARGEST_PAGE,
        redirects: Redirects::Return,
        web_ports_only: true,
        ..CallOptions::default()
    }
}

/// The address an answer leads to, when it is a redirect.
fn redirected(answer: &HttpAnswer) -> Option<&str> {
    let moved = (300..400).contains(&answer.status);
    if !moved {
        return None;
    }
    answer.header("location")
}

async fn fetch(outbound: &dyn Outbound, url: &Url) -> Option<HttpAnswer> {
    let request = HttpRequest::get(url.clone())
        .header("accept", "text/html,text/plain;q=0.8")
        .options(options());
    outbound.send(request).await.ok()
}

/// The page at an address, as long as it and every redirect on the way belong to the site of the address `site`.
pub async fn read(outbound: &dyn Outbound, address: &str, site: &str) -> OnePage {
    let Ok(mut url) = Url::parse(address) else {
        return OnePage::Unreadable;
    };
    // The address is told as it was asked for until a redirect leads to another.
    let mut told = address.to_owned();
    for _ in 0..=MOST_REDIRECTS {
        if !on_site(url.as_str(), site) {
            return OnePage::Unreadable;
        }
        let Some(answer) = fetch(outbound, &url).await else {
            return OnePage::Unreadable;
        };
        if let Some(location) = redirected(&answer) {
            let Ok(next) = url.join(location) else {
                return OnePage::Unreadable;
            };
            told = next.to_string();
            url = next;
            continue;
        }
        if matches!(answer.status, 404 | 410) {
            return OnePage::Gone { url: told };
        }
        if !answer.is_success() {
            return OnePage::Unreadable;
        }
        return OnePage::Found {
            url: told,
            body: answer.text().into_owned(),
            robots: answer.header("x-robots-tag").map(str::to_owned),
        };
    }
    OnePage::Unreadable
}
