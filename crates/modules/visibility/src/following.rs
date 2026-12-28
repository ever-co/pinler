// SPDX-License-Identifier: Apache-2.0
//! Follows the links of an answer that lead to their page only by a redirect, through the guarded client: each hop is
//! one call whose redirect is given back and not followed, and only the address it sends to is read, never a body. A
//! hop that lands on the site the engine named ends the follow, so the page itself is never asked for here.

use std::collections::HashMap;

use ever_pinler_answer_engine_api::EngineAnswer;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpRequest, HttpStream, Outbound, Redirects};
use futures_util::StreamExt as _;
use futures_util::stream;
use url::Url;

use crate::domain::wrapped::{is_on, named_site};

/// The most links of one answer that are followed.
const MOST_FOLLOWED: usize = 20;
/// How many are followed at once.
const AT_ONCE: usize = 4;
/// The most redirects of one link.
const MOST_HOPS: usize = 3;
/// The longest wait for one hop.
const HOP_TIMEOUT_MS: u64 = 4_000;
/// The body of a hop is never read; this bounds what the client may take.
const LARGEST_ANSWER: u64 = 64 * 1024;

/// Where the links of an answer that lead elsewhere by a redirect end, by the link as returned. A link that cannot be
/// followed is not in it, and is kept as returned.
pub(crate) async fn where_wrapped_links_lead(
    outbound: &dyn Outbound,
    answer: &EngineAnswer,
) -> HashMap<String, String> {
    let mut wrapped: Vec<(String, String)> = Vec::new();
    for link in &answer.links {
        let Some(site) = named_site(&link.url, link.title.as_deref()) else {
            continue;
        };
        let new = wrapped.iter().all(|(url, _)| *url != link.url);
        if new && wrapped.len() < MOST_FOLLOWED {
            wrapped.push((link.url.clone(), site));
        }
    }
    let follows = wrapped.into_iter().map(|(url, site)| async move {
        let page = follow(outbound, &url, &site).await;
        page.map(|page| (url, page))
    });
    let led: Vec<Option<(String, String)>> = stream::iter(follows)
        .buffer_unordered(AT_ONCE)
        .collect()
        .await;
    led.into_iter().flatten().collect()
}

/// The address a link is sent to, hop by hop, until it is on the site the engine named.
async fn follow(outbound: &dyn Outbound, url: &str, site: &str) -> Option<String> {
    let mut address = Url::parse(url).ok()?;
    for _ in 0..MOST_HOPS {
        let request = HttpRequest::get(address.clone()).options(options());
        let answer = outbound.open(request).await.ok()?;
        let location = sent_to(&answer)?;
        address = address.join(location).ok()?;
        if is_on(address.as_str(), site) {
            return Some(address.to_string());
        }
    }
    None
}

fn options() -> CallOptions {
    CallOptions {
        timeout_ms: HOP_TIMEOUT_MS,
        max_bytes: LARGEST_ANSWER,
        redirects: Redirects::Return,
        web_ports_only: true,
        ..CallOptions::default()
    }
}

/// The address an answer sends to, when it is a redirect.
fn sent_to(answer: &HttpStream) -> Option<&str> {
    let moved = (300..400).contains(&answer.status);
    if !moved {
        return None;
    }
    answer.header("location")
}
