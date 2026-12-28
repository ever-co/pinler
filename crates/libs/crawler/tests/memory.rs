// SPDX-License-Identifier: Apache-2.0
//! The memory of a crawl stays flat: reading 10,000 pages needs about as much as reading 1,000.

mod web;

use std::sync::Arc;

use ever_pinler_crawler::scope::Scope;
use ever_pinler_crawler::{Limits, Start};
use peak_alloc::PeakAlloc;
use web::{FAST, MadeUpClock, ROUND_TIME, Reply, Web, crawler, shop_number, shop_page, url};

#[global_allocator]
static MEMORY: PeakAlloc = PeakAlloc;

const PAGES: u32 = 10_000;

/// Reads `most_pages` pages of a site of 10,000 pages of about 4 kB each, and says the most memory the crawl held
/// at once, in megabytes.
async fn peak_of_crawl(most_pages: u32) -> f32 {
    let clock = Arc::new(MadeUpClock::default());
    let web = Web::new(clock.clone()).site("big.test", |asked| {
        if asked.path() == "/" {
            return Reply::html("<a href=/p/0>All</a>");
        }
        match shop_number(asked) {
            Some(number) if number < PAGES => Reply::html(shop_page(number, PAGES, 80)),
            _ => Reply::status(404),
        }
    });
    let web = Arc::new(web);
    let crawler = crawler(&web, &clock, Scope::of_host("big.test"), FAST);
    let start = Start {
        addresses: vec![url("https://big.test/")],
        sitemaps: Vec::new(),
        reads_sitemaps: true,
        sitemaps_for_at_most: ROUND_TIME,
        limits: Limits {
            most_pages,
            deepest: 100,
            follows_nofollow: false,
        },
    };
    MEMORY.reset_peak_usage();
    let before = MEMORY.current_usage_as_mb();
    let mut begun = crawler.begin(&start).await;
    let mut read = 0;
    loop {
        let round = crawler.walk(&mut begun.frontier, 50, ROUND_TIME).await;
        if round.is_empty() {
            break;
        }
        read += round.len();
    }
    assert_eq!(read, most_pages as usize);
    MEMORY.peak_usage_as_mb() - before
}

#[tokio::test(flavor = "current_thread")]
async fn memory_stays_flat_at_ten_thousand_pages() {
    let small = peak_of_crawl(1_000).await;
    let large = peak_of_crawl(PAGES).await;
    println!("1,000 pages took {small:.1} MB at most, 10,000 pages {large:.1} MB");
    assert!(
        large < small + 8.0,
        "1,000 pages took {small:.1} MB, 10,000 took {large:.1} MB"
    );
    assert!(large < 48.0, "10,000 pages took {large:.1} MB");
}
