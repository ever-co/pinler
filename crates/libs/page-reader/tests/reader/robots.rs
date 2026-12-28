// SPDX-License-Identifier: Apache-2.0
//! Which pages the robots file of a site opens, as the old crawler read it.

use std::collections::BTreeMap;

use ever_pinler_page_reader::{Budget, PAGE, Site};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{DOMAIN, PLENTY, answer, at, page, reader, site};

#[derive(Deserialize)]
struct Corpus {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    what: String,
    robots: String,
    status: u16,
    /// The status of each page, or why it was not read.
    paths: BTreeMap<String, Value>,
    sitemaps: Value,
}

fn robots_file(case: &Case) -> Value {
    let headers = match case.what.as_str() {
        "redirected inside the site" => json!({ "location": "/robots-moved.txt" }),
        "redirected to another site" => {
            json!({ "location": "https://other.example.test/robots.txt" })
        }
        _ => json!({}),
    };
    answer(case.status, &headers, &case.robots)
}

#[tokio::test(start_paused = true)]
async fn every_robots_file_opens_and_closes_the_pages_it_did() {
    let file = include_str!("../../../../../tests/golden/extensions/corpus-robots.json");
    let corpus: Corpus = serde_json::from_str(file).expect("the corpus");
    for case in corpus.cases {
        let web = site(&[
            ("/robots.txt", robots_file(&case)),
            (
                "/robots-moved.txt",
                page("User-agent: *\nDisallow: /private"),
            ),
        ]);
        let reader = reader(&web);
        for (path, expected) in &case.paths {
            let budget = Budget::new(&reader, PLENTY);
            let mut site = Site::new(DOMAIN.to_owned(), &budget);
            let read = match site.read(&at(path), PAGE).await {
                Ok(answer) => json!(answer.status),
                Err(failure) => json!(failure.to_string()),
            };
            assert_eq!(read, *expected, "{}: {path}", case.what);
        }
        let budget = Budget::new(&reader, PLENTY);
        let mut site = Site::new(DOMAIN.to_owned(), &budget);
        let declared = match site.declared_sitemaps(&at("/")).await {
            Ok(declared) => json!({ "output": declared }),
            Err(failure) => json!({ "error": failure.to_string() }),
        };
        assert_eq!(declared, case.sitemaps, "{}", case.what);
    }
}
