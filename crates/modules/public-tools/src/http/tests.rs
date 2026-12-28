// SPDX-License-Identifier: Apache-2.0

mod document;
mod keywords;
mod pages;
mod writing;

use std::net::IpAddr;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use ever_pinler_core::principal::Principal;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_http::ClientAddress;
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_research_provider_api::ResearchProvider;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};
use time::Duration;

use crate::PublicToolsModule;
use crate::settings::tests::env;
use crate::settings::{CRAWLER_ADDRESSES, SWITCH};

const HERE: &str = "198.51.100.7";
const THERE: &str = "203.0.113.9";

/// A server with the free tools.
struct Server {
    host: TestHost,
    module: PublicToolsModule,
    database: Arc<TestDatabase>,
}

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl Server {
    async fn with(values: &[(&str, &str)]) -> Self {
        let migrations = PublicToolsModule::default().migrations();
        let database = TestDatabase::migrated(migrations).await;
        Self::on(Arc::new(database), values).await
    }

    async fn on(database: Arc<TestDatabase>, values: &[(&str, &str)]) -> Self {
        Self {
            host: TestHost::new(database.app().await).env(env(values)),
            module: PublicToolsModule::default(),
            database,
        }
    }

    /// One more server of the same installation.
    async fn another(&self, values: &[(&str, &str)]) -> Self {
        Self::on(Arc::clone(&self.database), values).await
    }

    /// A server that reaches these pages.
    async fn with_web(web: Arc<dyn Outbound>) -> Self {
        Self::with(&[]).await.reaching(web)
    }

    /// The server with this in the place of the internet.
    fn reaching(mut self, web: Arc<dyn Outbound>) -> Self {
        self.host = self.host.outbound(web);
        self
    }

    /// The server with this supplier, which has an account of the operator.
    fn with_supplier(mut self, supplier: Arc<dyn ResearchProvider>) -> Self {
        self.host = self.host.offer(supplier);
        self
    }

    /// Asks from an address, for nobody or for a caller.
    async fn ask(
        &self,
        (address, caller): (&str, Option<&Principal>),
        path: &str,
        body: Option<Value>,
    ) -> Answer {
        let method = if body.is_some() {
            Method::POST
        } else {
            Method::GET
        };
        let address: IpAddr = address.parse().expect("an address");
        let request = Request::builder()
            .method(method)
            .uri(format!("/v1/public-tools{path}"))
            .header(header::CONTENT_TYPE, "application/json")
            .extension(ClientAddress(address))
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())));
        let request = request.expect("a request");
        let answer = self.host.send(&self.module, caller, request).await;
        let (parts, body) = answer.into_parts();
        let body = to_bytes(body, 10_000_000).await.expect("a body");
        Answer {
            status: parts.status,
            headers: parts.headers,
            body: serde_json::from_slice(&body).expect("json"),
        }
    }

    async fn get(&self, path: &str) -> Answer {
        self.ask((HERE, None), path, None).await
    }

    async fn post(&self, path: &str, body: Value) -> Answer {
        self.ask((HERE, None), path, Some(body)).await
    }
}

fn header_of<'a>(answer: &'a Answer, name: &str) -> &'a str {
    let value = answer
        .headers
        .get(name)
        .and_then(|value| value.to_str().ok());
    value.unwrap_or_default()
}

#[tokio::test]
async fn the_catalogue_lists_every_tool_with_its_limit() {
    let server = Server::with(&[]).await;
    let answer = server.get("").await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(header_of(&answer, "cache-control"), "public, max-age=300");
    let tools = answer.body["tools"].as_array().expect("tools");
    let ids: Vec<&str> = tools
        .iter()
        .filter_map(|tool| tool["id"].as_str())
        .collect();
    let expected = [
        "outline",
        "sitemap-urls",
        "canonical",
        "broken-links-page",
        "broken-links-site",
        "robots-txt",
        "structured-data",
        "readability",
        "title-ideas",
        "meta-descriptions",
        "keyword-difficulty",
        "crawler",
    ];
    assert_eq!(ids, expected);
    let missing = tools.iter().filter(|tool| tool["available"] == false);
    let missing: Vec<&Value> = missing.map(|tool| &tool["id"]).collect();
    assert_eq!(
        missing,
        ["title-ideas", "meta-descriptions", "keyword-difficulty"]
    );
    let limits: Vec<Value> = tools.iter().map(|tool| tool["limit"].clone()).collect();
    let limit = |count: u32, minutes: u32| json!({ "perClient": count, "windowMinutes": minutes });
    let (check, site) = (limit(30, 10), limit(3, 60));
    let (text, model, keywords) = (limit(120, 10), limit(10, 60), limit(5, 60));
    let expected = [
        check.clone(),
        check.clone(),
        check.clone(),
        check.clone(),
        site,
        check,
        text.clone(),
        text,
        model.clone(),
        model,
        keywords,
        Value::Null,
    ];
    assert_eq!(limits, expected);
    let sizes = json!({
        "linksPerPage": 150, "linksPerSite": 200, "sitePages": 10, "sitemapUrls": 5000, "keywords": 10,
    });
    assert_eq!(answer.body["limits"], sizes);
}

#[tokio::test]
async fn the_crawler_says_who_it_is_and_where_it_calls_from() {
    let server = Server::with(&[(CRAWLER_ADDRESSES, "192.0.2.10, 192.0.2.11")]).await;
    let answer = server.get("/crawler").await;
    let expected = json!({
        "userAgent": "EverPinler/0.1",
        "robotsToken": "EverPinler",
        "obeysRobotsTxt": true,
        "maxCrawlDelaySeconds": 5,
        "addresses": ["192.0.2.10", "192.0.2.11"],
    });
    assert_eq!((answer.status, &answer.body), (StatusCode::OK, &expected));
    assert_eq!(header_of(&answer, "cache-control"), "public, max-age=300");
}

#[tokio::test]
async fn an_installation_without_the_tools_has_none_of_them() {
    let server = Server::with(&[(SWITCH, "off")]).await;
    let text = json!({ "text": "A text." });
    let article = json!({ "kind": "article", "fields": {} });
    let answers = [
        server.get("").await,
        server.get("/crawler").await,
        server.post("/readability", text).await,
        server.post("/structured-data", article).await,
        server.get("/outline?url=example.com").await,
        server.get("/sitemap-urls?url=example.com").await,
        server.get("/canonical?url=example.com").await,
        server.get("/broken-links?url=example.com").await,
        server.post("/robots-txt", json!({ "text": "" })).await,
        server
            .post("/robots-txt", json!({ "url": "example.com" }))
            .await,
    ];
    for answer in answers {
        assert_eq!(answer.status, StatusCode::NOT_FOUND);
        let sentence = "The free tools are turned off on this installation.";
        assert_eq!(answer.body["message"], sentence);
    }
    let wrong = server.post("/readability", json!({})).await;
    assert_eq!(
        wrong.status,
        StatusCode::BAD_REQUEST,
        "the input is read first"
    );
}

#[tokio::test]
async fn a_text_is_measured() {
    let server = Server::with(&[]).await;
    let text = json!({ "text": "The cat sat. The dog ran." });
    let answer = server.post("/readability", text).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.body["sentences"], 2);
    assert_eq!(answer.body["words"], 6);
    assert_eq!(answer.body["band"], "very easy");
}

#[tokio::test]
async fn a_text_has_one_to_a_hundred_thousand_characters() {
    let server = Server::with(&[]).await;
    let longest = "é".repeat(100_000);
    let status = async |text: Value| {
        let answer = server.post("/readability", json!({ "text": text })).await;
        answer.status
    };
    assert_eq!(status(json!(longest)).await, StatusCode::OK);
    assert_eq!(status(json!(longest + "é")).await, StatusCode::BAD_REQUEST);
    for wrong in [json!(""), json!(12), Value::Null] {
        assert_eq!(
            status(wrong.clone()).await,
            StatusCode::BAD_REQUEST,
            "{wrong}"
        );
    }
}

#[tokio::test]
async fn structured_data_comes_with_its_script_and_its_problems() {
    let server = Server::with(&[]).await;
    let pairs = json!({ "items": [{ "question": "Q?", "answer": "A." }] });
    let body = json!({ "kind": "faq", "fields": pairs });
    let answer = server.post("/structured-data", body).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.body["json"]["@type"], "FAQPage");
    let script = answer.body["script"].as_str().expect("a script");
    assert!(
        script.starts_with("<script type=\"application/ld+json\">"),
        "{script}"
    );

    let wrong =
        json!({ "kind": "article", "fields": { "datePublished": "soon", "unknown": true } });
    let answer = server.post("/structured-data", wrong).await;
    assert_eq!(
        answer.status,
        StatusCode::OK,
        "a wrong field is told in the answer"
    );
    let issues = answer.body["issues"].as_array().expect("issues");
    let date = issues
        .iter()
        .find(|issue| issue["field"] == "datePublished");
    let severity = date.map(|issue| &issue["severity"]);
    assert_eq!(severity, Some(&json!("error")), "{issues:?}");

    for body in [
        json!({ "kind": "recipe", "fields": {} }),
        json!({ "kind": "article", "fields": [] }),
        json!({ "kind": "article" }),
        json!({ "kind": "article", "fields": {}, "more": 1 }),
    ] {
        let answer = server.post("/structured-data", body.clone()).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{body}");
    }
}

#[tokio::test]
async fn an_faq_and_a_question_keep_to_their_sizes() {
    let server = Server::with(&[]).await;
    let status = async |kind: &str, fields: Value| {
        let body = json!({ "kind": kind, "fields": fields });
        let answer = server.post("/structured-data", body).await;
        (answer.status, answer.body["message"].clone())
    };
    let pairs = |question: String, answer: String, count: usize| {
        let pair = json!({ "question": question, "answer": answer });
        json!({ "items": vec![pair; count] })
    };
    let question = |name: String, text: String, answer: String, count: usize| {
        let answers = vec![json!({ "text": answer }); count];
        json!({ "question": { "name": name, "text": text }, "answers": answers })
    };
    // Two units of UTF-16 each.
    let wide = |count: usize| "\u{1f600}".repeat(count);
    let a = |count: usize| "a".repeat(count);
    let fitting = [
        ("faq", pairs(wide(200), a(5000), 100)),
        ("qa", question(a(400), wide(2500), a(100), 50)),
        ("qa", question(a(1), a(1), wide(5000), 1)),
        ("article", json!({ "headline": a(10_000) })),
        ("faq", json!({ "items": "none" })),
    ];
    for (kind, fields) in fitting {
        assert_eq!(status(kind, fields).await.0, StatusCode::OK, "{kind}");
    }
    let too_long = [
        ("faq", pairs(wide(200) + "a", a(1), 1)),
        ("faq", pairs(a(1), "<a".repeat(2501), 1)),
        ("faq", pairs(a(1), a(1), 101)),
        ("qa", question(a(401), a(1), a(1), 1)),
        ("qa", question(a(1), wide(2500) + "a", a(1), 1)),
        ("qa", question(a(1), a(1), wide(5000) + "a", 1)),
        ("qa", question(a(1), a(1), a(1), 51)),
    ];
    for (kind, fields) in too_long {
        let (status, message) = status(kind, fields).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(message, super::structured::TOO_LONG);
    }
}

#[tokio::test]
async fn a_caller_waits_after_the_last_check_of_a_window() {
    let server = Server::with(&[]).await;
    let measure = async |address: &str, caller: Option<&Principal>| {
        let body = Some(json!({ "text": "A text." }));
        server.ask((address, caller), "/readability", body).await
    };
    for call in 0..120 {
        assert_eq!(
            measure(HERE, None).await.status,
            StatusCode::OK,
            "call {call}"
        );
    }
    server.host.clock().advance(Duration::MINUTE);
    let refused = measure(HERE, None).await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(header_of(&refused, "retry-after"), "540");
    let sentence = "You have run 120 of these checks in 10 minutes.";
    assert_eq!(refused.body["message"], sentence);
    assert_eq!(refused.body["statusCode"], 429);

    let caller = operator_of(&two_workspaces()[0]);
    for (address, caller) in [(HERE, Some(&caller)), (THERE, None)] {
        assert_eq!(measure(address, caller).await.status, StatusCode::OK);
    }
    server.host.clock().advance(Duration::minutes(9));
    assert_eq!(measure(HERE, None).await.status, StatusCode::OK);
}
