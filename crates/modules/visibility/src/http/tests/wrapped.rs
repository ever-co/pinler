// SPDX-License-Identifier: Apache-2.0
//! Links an engine wraps are kept as the page they lead to: one that carries its page is opened without a call, and one
//! whose title names another site is followed through the guarded client, one redirect at a time.

use std::sync::Arc;

use ever_pinler_plugin_api::testing::recorded::Recorded;
use serde_json::json;
use time::Duration;

use super::sampling::{Answering, choice};
use super::server_with_engine;

#[tokio::test]
async fn the_wrapped_links_of_two_recorded_engines_lead_to_their_sites() {
    let engine = Answering::linking(&json!([
        // As the app route of the fake engine plugin returns it.
        { "url": "https://www.example.com/redirect?target=https%3A%2F%2Facme.test%2F" },
        // As the grounded answers of the Gemini plugin name their sources: a redirect, titled with the site.
        { "url": "https://redirect.example.com/abc", "title": "acme.example.com" },
        { "url": "https://redirect.example.com/def", "title": "birch.example.com" },
        { "url": "https://redirect.example.com/gone", "title": "cedar.example.com" },
    ]));
    let recorded = Arc::new(Recorded::from_files(&[include_str!(
        "../../../fixtures/wrapped-links.json"
    )]));
    let mut server = server_with_engine(engine).await;
    server.host = server.host.outbound(recorded.clone());
    server.choose(&[choice("test-search", 1, true)]).await;
    server.plan_turn().await;
    server.host.clock().advance(Duration::minutes(2));
    let engine = server.engine_id("test-search").await;
    let first = server.slots_of(engine).await.remove(0);
    server.sample(first.id).await.expect("the slot was asked");

    let answer = server.answer_of_slot(first.id).await;
    let kept = server.kept_with(answer.id).await;
    assert_eq!(
        kept.links,
        [
            [
                "https://www.example.com/redirect?target=https%3A%2F%2Facme.test%2F",
                "https://acme.test/",
                "acme.test/",
                "acme.test",
            ],
            [
                "https://redirect.example.com/abc",
                "https://acme.example.com/salons",
                "acme.example.com/salons",
                "acme.example.com",
            ],
            [
                "https://redirect.example.com/def",
                "https://www.birch.example.com/pricing",
                "birch.example.com/pricing",
                "birch.example.com",
            ],
            [
                "https://redirect.example.com/gone",
                "https://redirect.example.com/gone",
                "redirect.example.com/gone",
                "redirect.example.com",
            ],
        ],
        "each wrapped link is kept as its page; one that leads nowhere stays as returned"
    );
    let mut asked: Vec<String> = recorded
        .asked()
        .iter()
        .map(|request| request.url.to_string())
        .collect();
    asked.sort();
    assert_eq!(
        asked,
        [
            "https://redirect.example.com/abc",
            "https://redirect.example.com/def",
            "https://redirect.example.com/gone",
            "https://redirect.example.com/hop?to=birch",
        ],
        "a link that carries its page needs no call, and the page itself is never asked for"
    );
    assert_eq!(recorded.unanswered(), Vec::<String>::new());
}
