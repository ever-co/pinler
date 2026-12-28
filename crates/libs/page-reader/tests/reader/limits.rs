// SPDX-License-Identifier: Apache-2.0
//! How far the reader goes for one page and for one piece of work.

use std::time::Duration;

use ever_pinler_page_reader::{Budget, Failure, Limits, PAGE, Site};
use ever_pinler_plugin_api::outbound::{HttpRequest, Redirects};
use serde_json::{Value, json};

use crate::{DOMAIN, PLENTY, answer, asked, at, led_to, page, reader, site};

#[tokio::test(start_paused = true)]
async fn four_redirects_are_followed_and_the_robots_file_is_asked_at_each() {
    let chain = |length: usize| -> Vec<(String, Value)> {
        let step = |number: usize| {
            (
                format!("/step-{number}"),
                led_to(&format!("/step-{}", number + 1)),
            )
        };
        (0..length).map(step).collect()
    };
    let robots = "User-agent: *\nDisallow: /closed";
    for (length, ends) in [
        (4, Ok(at("/step-4"))),
        (5, Err("Page exceeds redirect limit.")),
    ] {
        let steps = chain(length);
        let mut answers = vec![("/robots.txt", page(robots))];
        answers.extend(
            steps
                .iter()
                .map(|(path, answer)| (path.as_str(), answer.clone())),
        );
        let web = site(&answers);
        let reader = reader(&web);
        let budget = Budget::new(&reader, PLENTY);
        let read = Site::new(DOMAIN.to_owned(), &budget)
            .read(&at("/step-0"), PAGE)
            .await;
        let read = read
            .map(|answer| answer.url)
            .map_err(|failure| failure.to_string());
        assert_eq!(read, ends.map_err(str::to_owned));
    }
    let web = site(&[("/robots.txt", page(robots)), ("/open", led_to("/closed"))]);
    let reader = reader(&web);
    let budget = Budget::new(&reader, PLENTY);
    let read = Site::new(DOMAIN.to_owned(), &budget)
        .read(&at("/open"), PAGE)
        .await;
    assert_eq!(read.expect_err("a closed page"), Failure::Disallowed);
    assert_eq!(
        asked(&web),
        [at("/robots.txt"), at("/open")].map(String::from)
    );
}

#[tokio::test(start_paused = true)]
async fn a_redirect_to_another_site_is_told_and_not_followed() {
    let elsewhere = "https://other.example.test/x";
    let web = site(&[
        ("/go", led_to(elsewhere)),
        ("/lost", answer(302, &json!({}), "")),
    ]);
    let reader = reader(&web);
    let budget = Budget::new(&reader, PLENTY);
    let mut site = Site::new(DOMAIN.to_owned(), &budget);
    let read = site.read(&at("/go"), PAGE).await.expect_err("another site");
    assert_eq!(
        read,
        Failure::OtherSite(elsewhere.parse().expect("an address"))
    );
    let read = site.read(&at("/lost"), PAGE).await.expect_err("nowhere");
    assert_eq!(read.to_string(), "Redirect is missing its destination.");
    for (path, sentence) in [
        (
            "https://shop.example.test:8443/",
            "The crawl is limited to public pages on the project domain.",
        ),
        (
            "https://other.example.test/",
            "The crawl is limited to public pages on the project domain.",
        ),
    ] {
        let url = path.parse().expect("an address");
        let read = site.read(&url, PAGE).await.expect_err("out of scope");
        assert_eq!(read.to_string(), sentence);
    }
    assert!(
        asked(&web)
            .iter()
            .all(|url| url.starts_with("https://shop.example.test/"))
    );
}

#[tokio::test(start_paused = true)]
async fn the_first_limit_ends_the_work_and_no_request_follows() {
    let long = "a".repeat(2_000_001);
    let web = site(&[
        ("/long", page(&long)),
        ("/half", page(&"b".repeat(600_000))),
    ]);
    let reader = reader(&web);

    let budget = Budget::new(&reader, PLENTY);
    let mut one = Site::new(DOMAIN.to_owned(), &budget);
    let read = one.read(&at("/long"), PAGE).await.expect_err("a long page");
    assert_eq!(read.to_string(), "Page exceeds the 2 MB collection limit.");
    assert!(
        one.read(&at("/"), PAGE).await.is_ok(),
        "one page ends no work"
    );

    let few = Limits {
        requests: 2,
        ..PLENTY
    };
    let budget = Budget::new(&reader, few);
    let mut two = Site::new(DOMAIN.to_owned(), &budget);
    assert!(two.read(&at("/a"), PAGE).await.is_ok());
    let requests = "The HTTP request limit was reached.";
    let read = two.read(&at("/b"), PAGE).await;
    assert_eq!(read.expect_err("no request left"), Failure::Limit(requests));
    let later = budget.end("Another limit.");
    assert_eq!(later, Failure::Limit(requests), "the first one is told");
    assert_eq!(budget.usage().requests, 2);

    let small = Limits {
        bytes: 1_000_000,
        ..PLENTY
    };
    let budget = Budget::new(&reader, small);
    let mut three = Site::new(DOMAIN.to_owned(), &budget);
    assert!(three.read(&at("/half"), PAGE).await.is_ok());
    let read = three
        .read(&at("/half"), PAGE)
        .await
        .expect_err("too many bytes");
    assert_eq!(
        read,
        Failure::Limit("The total transfer limit was reached.")
    );
}

#[tokio::test(start_paused = true)]
async fn a_pause_the_site_asks_for_is_waited_for_and_never_past_the_end() {
    let web = site(&[("/robots.txt", page("User-agent: *\nCrawl-delay: 4"))]);
    let reader = reader(&web);
    let short = Limits {
        time: Duration::from_secs(10),
        ..PLENTY
    };
    let budget = Budget::new(&reader, short);
    let mut site = Site::new(DOMAIN.to_owned(), &budget);
    for (path, seconds) in [("/a", 0), ("/b", 4), ("/c", 8)] {
        assert!(site.read(&at(path), PAGE).await.is_ok());
        assert_eq!(budget.usage().time.as_secs(), seconds, "{path}");
    }
    let read = site.read(&at("/d"), PAGE).await.expect_err("no time left");
    assert_eq!(
        read,
        Failure::Limit("The crawl duration limit was reached.")
    );
    assert_eq!(budget.usage().time.as_secs(), 10);
}

/// The guarded client keeps these; the reader has to ask it for them.
#[tokio::test(start_paused = true)]
async fn every_request_names_the_crawler_and_its_limits() {
    let web = site(&[]);
    let reader = reader(&web);
    let budget = Budget::new(&reader, PLENTY);
    let read = Site::new(DOMAIN.to_owned(), &budget)
        .read(&at("/"), PAGE)
        .await;
    assert!(read.is_ok());
    let header = |request: &HttpRequest, name: &str| {
        let found = request.headers.iter().find(|(header, _)| header == name);
        found.map(|(_, value)| value.clone())
    };
    for request in web.asked() {
        assert_eq!(
            header(&request, "user-agent").as_deref(),
            Some("EverPinler/0.1")
        );
        let accept = header(&request, "accept");
        assert_eq!(accept.as_deref(), Some("text/html,text/plain;q=0.8"));
        let options = &request.options;
        assert_eq!((options.timeout_ms, options.max_bytes), (12_000, 2_000_000));
        assert_eq!(options.redirects, Redirects::Return);
        assert!(options.web_ports_only && options.lookup_gate.is_none());
    }
}
