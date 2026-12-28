// SPDX-License-Identifier: Apache-2.0
//! The pages a site lists, as the old reader listed them.

use std::collections::BTreeMap;

use ever_pinler_crawler::sitemap::ListKind;
use ever_pinler_page_reader::sitemaps::{FileRead, Found, Limits, NamedBy, Outcome, discover};
use ever_pinler_page_reader::{Budget, Site};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use url::Url;

use crate::{DOMAIN, PLENTY, answer, at, reader, site};

#[derive(Deserialize)]
struct Corpus {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    what: String,
    documents: BTreeMap<String, Document>,
    sitemap_pages: Value,
    discover_sitemaps: Value,
}

#[derive(Deserialize)]
struct Document {
    status: u16,
    body: String,
}

/// What was found as the old search told it.
fn as_before(found: &Found, limits: Limits) -> Value {
    let pages = found.pages.iter();
    let pages: Vec<[&str; 2]> = pages
        .map(|page| [page.url.as_str(), page.list.as_str()])
        .collect();
    let mut told = json!({
        "source": found.source.word(),
        "pages": pages,
        "documents": found.files.iter().map(document).collect::<Vec<_>>(),
        "read": found.read,
        "candidates": found.considered,
        "skippedLocations": found.skipped,
        "reasons": found.notes,
        "limits": {
            "documents": limits.documents,
            "indexDepth": limits.index_depth,
            "entries": limits.entries,
            "robotsDeclarations": limits.declarations,
            "responseBytes": limits.bytes,
        },
    });
    if let Some(declared) = found.declared {
        told["declaredCount"] = json!(declared);
    }
    told
}

fn document(file: &FileRead) -> Value {
    let source = match &file.named_by {
        NamedBy::Start(source) => source.word(),
        NamedBy::Index(index) => index.as_str(),
    };
    let mut details = Map::new();
    details.insert("source".into(), json!(source));
    details.insert("depth".into(), json!(file.depth));
    if let Some((url, status)) = &file.answered {
        details.insert("finalUrl".into(), json!(url));
        details.insert("httpStatus".into(), json!(status));
    }
    let value = match &file.outcome {
        Outcome::Listed {
            kind,
            entries,
            considered,
        } => {
            details.insert("entriesFound".into(), json!(entries));
            details.insert("entriesConsidered".into(), json!(considered));
            match kind {
                ListKind::Pages => "urlset",
                ListKind::Lists => "sitemapindex",
            }
        }
        Outcome::AlreadyRead => "Already read",
        Outcome::Unavailable(failure) => {
            details.insert("reason".into(), json!(failure.to_string()));
            "Unavailable"
        }
    };
    json!({
        "kind": "sitemap-document",
        "label": "Sitemap document",
        "url": file.url,
        "value": value,
        "details": details,
    })
}

fn as_link_hub(found: &Found) -> Value {
    let pages: Vec<&str> = found.pages.iter().map(|page| page.url.as_str()).collect();
    json!({
        "pages": pages,
        "reasons": found.notes,
        "read": found.read,
        "complete": found.is_complete(),
    })
}

#[tokio::test(start_paused = true)]
async fn every_sitemap_lists_the_pages_it_did() {
    let file = include_str!("../../../../../tests/golden/extensions/corpus-sitemaps.json");
    let corpus: Corpus = serde_json::from_str(file).expect("the corpus");
    for case in corpus.cases {
        let answers: Vec<(&str, Value)> = case
            .documents
            .iter()
            .map(|(path, document)| {
                let answer = answer(document.status, &json!({}), &document.body);
                (path.as_str(), answer)
            })
            .collect();
        let web = site(&answers);
        let reader = reader(&web);
        let budget = Budget::new(&reader, PLENTY);
        let mut site = Site::new(DOMAIN.to_owned(), &budget);
        let found = discover(&mut site, &at("/"), None, Limits::LINK_HUB).await;
        let told = json!({ "output": as_before(&found, Limits::LINK_HUB) });
        assert_eq!(told, case.discover_sitemaps, "{}", case.what);
        let told = json!({ "output": as_link_hub(&found) });
        assert_eq!(told, case.sitemap_pages, "{}", case.what);
    }
}

#[derive(Deserialize)]
struct OldCalls {
    tests: Vec<OldTest>,
}

#[derive(Deserialize)]
struct OldTest {
    calls: Vec<OldCall>,
}

#[derive(Deserialize)]
struct OldCall {
    #[serde(rename = "fn")]
    function: String,
    input: Value,
    #[serde(default)]
    exchanges: Vec<Value>,
    output: Option<Value>,
    error: Option<String>,
}

/// The links hub asked for the pages of a site four times in the old tests, once for a site that is not its own.
#[tokio::test(start_paused = true)]
async fn a_link_hub_gets_the_pages_the_robots_file_leaves_it() {
    let file = include_str!("../../../../../tests/golden/extensions/old-sitemaps.json");
    let file: OldCalls = serde_json::from_str(file).expect("the old calls");
    let calls = file.tests.into_iter().flat_map(|test| test.calls);
    let mut compared = 0;
    for call in calls.filter(|call| call.function == "sitemapPages") {
        let answers: Vec<(&str, Value)> = call
            .exchanges
            .iter()
            .map(|one| {
                let url = one["request"]["url"].as_str().expect("an address");
                (url, one["answer"].clone())
            })
            .collect();
        let address = |value: &Value| {
            value
                .as_str()
                .map(|url| Url::parse(url).expect("an address"))
        };
        let domain = call.input[0].as_str().expect("a domain").to_owned();
        let start = address(&call.input[1]).expect("a start");
        let given = address(&call.input[2]["sitemap"]);
        let web = site(&answers);
        let reader = reader(&web);
        let budget = Budget::new(&reader, PLENTY);
        let mut site = Site::new(domain.clone(), &budget);
        if let Some(error) = call.error {
            let refused = ever_pinler_page_reader::address::check_scope(&start, &domain);
            let refused = refused.expect_err("another site").to_string();
            assert_eq!(refused, error);
        } else {
            let found = discover(&mut site, &start, given.as_ref(), Limits::LINK_HUB).await;
            assert_eq!(Some(as_link_hub(&found)), call.output);
        }
        compared += 1;
    }
    assert_eq!(compared, 4);
}
