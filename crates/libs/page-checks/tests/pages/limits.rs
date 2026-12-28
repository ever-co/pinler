// SPDX-License-Identifier: Apache-2.0
//! What the checks do with a site that means harm, which the recorded cases do not show.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use ever_pinler_crawler::Clock;
use ever_pinler_page_checks::target;

use crate::web::{Body, Headers, Route, Web};

const PAGE: &str = "https://example.com/";

fn page(body: String) -> HashMap<String, Route> {
    let html = Route::Answers {
        status: 200,
        headers: Headers::Pairs(vec![("content-type".into(), "text/html".into())]),
        body: Body::Text(body),
        delay_ms: 0,
    };
    HashMap::from([(PAGE.to_owned(), html)])
}

#[test]
fn headings_inside_each_other_do_not_repeat_one_long_text() {
    let nested = "<h1><b>".repeat(500) + &"word ".repeat(100_000);
    let web = Web::of(page(nested));
    let start = target(PAGE).expect("an address");
    let outline = web.run(async |checks| checks.outline(&start).await);
    let outline = outline.expect("an outline");
    let longest = outline.headings.iter().map(|heading| heading.text.len());
    assert_eq!(longest.max(), Some(2_000));
    assert!(outline.headings.len() <= 500);
}

/// A clock that moves a second each time somebody looks at it.
#[derive(Default)]
struct Hurried(AtomicU64);

#[async_trait]
impl Clock for Hurried {
    fn now(&self) -> Duration {
        Duration::from_secs(self.0.fetch_add(1, Ordering::Relaxed))
    }

    async fn sleep(&self, how_long: Duration) {
        tokio::time::sleep(how_long).await;
    }
}

/// The time a page needs grows with the square of its depth: this one would take minutes.
#[test]
fn a_page_that_takes_too_long_to_read_ends_the_check() {
    let web = Web::of(page("<div>".repeat(390_000)));
    let start = target(PAGE).expect("an address");
    let clock = Arc::new(Hurried::default());
    let outline = web.run_with(clock, async |checks| checks.outline(&start).await);
    let refused = outline.expect_err("no outline").to_string();
    assert_eq!(refused, "The crawl duration limit was reached.");
}
