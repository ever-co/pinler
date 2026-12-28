// SPDX-License-Identifier: Apache-2.0
//! Bodies and queries against the rules of their types, from the bytes of a request to what a caller reads.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::BTreeSet;

use axum::Router;
use axum::body::{Body as Bytes, to_bytes};
use axum::http::{Request, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use ever_pinler_http::{Body, Paging, Path, Query};
use http_body_util::Limited;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tower::ServiceExt as _;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::{Array, ArrayBuilder, ObjectBuilder, Type};
use utoipa::{IntoParams, PartialSchema as _, ToSchema};
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum Tone {
    Plain,
    Warm,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum Consent {
    Yes,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Link {
    #[schema(format = "uri")]
    url: String,
    #[schema(minimum = 1, maximum = 10)]
    rank: i32,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Source {
    File {
        #[schema(min_length = 1)]
        name: String,
    },
    Site {
        depth: u8,
    },
}

/// The derive keeps no marks of a list, so a list with its own sentences is written out.
fn two_links_at_most() -> Array {
    let sentence = json!("Keep at most 2 links.");
    ArrayBuilder::new()
        .items(Link::schema())
        .max_items(Some(2))
        .extensions(Some(Extensions::from_iter([("x-too-many", sentence)])))
        .build()
}

fn one_topic_at_least() -> Array {
    let sentence = json!("Name one topic at least.");
    let topic = ObjectBuilder::new().schema_type(Type::String);
    ArrayBuilder::new()
        .items(topic.min_length(Some(1)).max_length(Some(5)))
        .min_items(Some(1))
        .extensions(Some(Extensions::from_iter([("x-too-few", sentence)])))
        .build()
}

#[derive(Debug, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
struct Draft {
    #[schema(min_length = 1, max_length = 5, extensions(("x-trim" = json!(true))))]
    title: Option<String>,
    #[schema(pattern = "^[a-z]{2}$", extensions(("x-message" = json!("Choose a language."))))]
    language: Option<String>,
    #[schema(min_items = 1, max_items = 3)]
    keywords: Option<BTreeSet<String>>,
    word_count: Option<i64>,
    pages: Option<i32>,
    #[schema(format = Email)]
    to: Option<String>,
    tone: Option<Tone>,
    consent: Option<Consent>,
    #[schema(schema_with = two_links_at_most)]
    links: Vec<Link>,
    #[schema(schema_with = one_topic_at_least)]
    topics: Option<Vec<String>>,
    source: Option<Source>,
    author: Option<Uuid>,
    #[schema(format = "email", extensions(("x-blank-is-null" = json!(true))))]
    contact: Option<String>,
    #[schema(nullable = false, extensions(("x-refuses-null" = json!(true)), ("x-message" = json!("Write a text."))))]
    body: Option<String>,
    #[schema(schema_with = as_sent)]
    entries: Option<Vec<Value>>,
}

fn as_sent() -> Array {
    let name = ObjectBuilder::new().schema_type(Type::String);
    let entry = ObjectBuilder::new()
        .property("name", name)
        .required("name")
        .extensions(Some(Extensions::from_iter([("x-as-sent", true)])));
    ArrayBuilder::new().items(entry).build()
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Required {
    name: String,
    agreed: bool,
    tone: Tone,
}

#[derive(Debug, Serialize, Deserialize, IntoParams)]
struct Filter {
    #[param(minimum = 1, maximum = 30)]
    days: Option<u32>,
    open: Option<bool>,
    tag: Option<Vec<String>>,
    #[param(inline)]
    tone: Option<Tone>,
}

fn app() -> Router {
    Router::new()
        .route(
            "/draft",
            post(|Body(draft): Body<Draft>| async { axum::Json(draft) }),
        )
        .route(
            "/required",
            post(|Body(all): Body<Required>| async { axum::Json(all) }),
        )
        .route(
            "/filter",
            get(|Query(filter): Query<Filter>| async { axum::Json(filter) }),
        )
        .route(
            "/page",
            get(|Query(page): Query<Paging<25>>| async move {
                axum::Json([page.limit(), page.offset()])
            }),
        )
        .route(
            "/one/{id}/at/{index}",
            get(|Path((id, index)): Path<(Uuid, u32)>| async move { format!("{id} {index}") }),
        )
        .route(
            "/one/{id}",
            get(|Path(id): Path<Uuid>| async move { id.to_string().into_response() }),
        )
}

async fn ask(request: Request<Bytes>) -> (StatusCode, Value) {
    let answer = app().oneshot(request).await.expect("an answer");
    let status = answer.status();
    let body = to_bytes(answer.into_body(), 10_000).await.expect("a body");
    let text = String::from_utf8(body.to_vec()).expect("a text");
    (status, serde_json::from_str(&text).unwrap_or(json!(text)))
}

async fn post_to(path: &str, body: impl Into<Bytes>) -> (StatusCode, Value) {
    let request = Request::post(path).header("content-type", "application/json");
    ask(request.body(body.into()).expect("a request")).await
}

async fn read(path: &str) -> (StatusCode, Value) {
    ask(Request::get(path).body(Bytes::empty()).expect("a request")).await
}

/// The sentence of a refused draft.
async fn refused(draft: Value) -> String {
    let (status, problem) = post_to("/draft", draft.to_string()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{problem}");
    problem["message"].as_str().expect("a sentence").to_owned()
}

#[tokio::test]
async fn a_body_that_keeps_to_the_rules_arrives() {
    let draft = json!({
        "title": "  tulip \u{feff}",
        "language": "nl",
        "keywords": ["bulb", "spring"],
        "wordCount": 1.0,
        "tone": "warm",
        "links": [{ "url": "https://example.com", "rank": 1e1 }],
        "source": { "kind": "site", "depth": 2 },
        "author": null,
        "to": "\"a b\"@example.org",
    });
    let (status, got) = post_to("/draft", draft.to_string()).await;
    assert_eq!(status, StatusCode::OK, "{got}");
    assert_eq!(got["title"], "tulip");
    assert_eq!(got["wordCount"], 1);
    assert_eq!(got["links"][0]["rank"], 10);
    assert_eq!(got["source"], json!({ "kind": "site", "depth": 2 }));
}

#[tokio::test]
async fn a_text_with_nothing_in_it_is_null_where_its_member_says_so() {
    for sent in [json!(""), json!(" \u{feff}"), Value::Null] {
        let (status, got) = post_to("/draft", json!({ "contact": sent }).to_string()).await;
        assert_eq!((status, &got["contact"]), (StatusCode::OK, &Value::Null));
    }
    let sentence = refused(json!({ "contact": "me" })).await;
    assert_eq!(sentence, "contact must be an email");
}

#[tokio::test]
async fn null_is_a_mistake_where_its_member_says_so() {
    let (status, _) = post_to("/draft", json!({ "source": null }).to_string()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(refused(json!({ "body": null })).await, "Write a text.");
}

/// The reader of the entries says itself what is wrong with one, and takes the others.
#[tokio::test]
async fn of_a_value_with_a_reader_of_its_own_only_the_type_is_checked() {
    let entries = json!([{ "name": 5, "other": true }, {}]);
    let (status, got) = post_to("/draft", json!({ "entries": entries }).to_string()).await;
    assert_eq!((status, &got["entries"]), (StatusCode::OK, &entries));
    let sentence = refused(json!({ "entries": ["text"] })).await;
    assert_eq!(sentence, "each value in entries must be an object");
}

/// U+0085 ends a line in some old files. The old product did not take it away.
#[tokio::test]
async fn only_what_the_old_product_took_for_a_space_is_taken_off_a_text() {
    for (sent, kept) in [
        ("\u{a0}tulip\u{2028}\n", "tulip"),
        ("\u{feff}tulip", "tulip"),
        ("\u{85}rose", "\u{85}rose"),
    ] {
        let (status, got) = post_to("/draft", json!({ "title": sent }).to_string()).await;
        assert_eq!(status, StatusCode::OK, "{got}");
        assert_eq!(got["title"], kept, "{sent:?}");
    }
}

#[tokio::test]
async fn no_body_is_an_empty_object() {
    let request = Request::post("/draft").body(Bytes::empty());
    let (status, _) = ask(request.expect("a request")).await;
    assert_eq!(status, StatusCode::OK);
    let (status, problem) = post_to("/required", "").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let sentence = "agreed must be a boolean value, name must be a string, \
                    tone must be one of the following values: plain, warm";
    assert_eq!(problem["message"], sentence);
    assert_eq!(problem["code"], "validation_failed");
}

#[tokio::test]
async fn every_rule_has_its_sentence() {
    for (draft, sentence) in [
        (
            json!({ "title": "" }),
            "title must be longer than or equal to 1 characters",
        ),
        (
            json!({ "title": "tulips" }),
            "title must be shorter than or equal to 5 characters",
        ),
        (json!({ "title": 5 }), "title must be a string"),
        (json!({ "language": "dutch" }), "Choose a language."),
        (
            json!({ "keywords": [] }),
            "keywords must contain at least 1 elements",
        ),
        (
            json!({ "keywords": ["a", "b", "c", "d"] }),
            "keywords must contain no more than 3 elements",
        ),
        (
            json!({ "keywords": [1, 2] }),
            "each value in keywords must be a string",
        ),
        (
            json!({ "keywords": ["a", "a"] }),
            "All keywords's elements must be unique",
        ),
        (
            json!({ "wordCount": 1.5 }),
            "wordCount must be an integer number",
        ),
        (
            json!({ "pages": 9_007_199_254_740_993_i64 }),
            "pages must not be greater than 2147483647",
        ),
        (json!({ "to": "a b@example.org" }), "to must be an email"),
        (json!({ "to": "\"a b\"" }), "to must be an email"),
        (
            json!({ "tone": "loud" }),
            "tone must be one of the following values: plain, warm",
        ),
        (json!({ "consent": "no" }), "consent must be equal to yes"),
        (json!({ "links": {} }), "links must be an array"),
        (json!({ "links": [{}, {}, {}] }), "Keep at most 2 links."),
        (json!({ "topics": [] }), "Name one topic at least."),
        (
            json!({ "topics": [1] }),
            "each value in topics must be a string",
        ),
        (
            json!({ "topics": [""] }),
            "each value in topics must be longer than or equal to 1 and shorter than or equal to 5 characters",
        ),
        (
            json!({ "topics": ["rose", "tulips"] }),
            "each value in topics must be longer than or equal to 1 and shorter than or equal to 5 characters",
        ),
        (
            json!({ "links": [{ "url": "x", "rank": 11 }] }),
            "links.0.rank must not be greater than 10, links.0.url must be a URL address",
        ),
        (
            json!({ "links": [{ "url": "https://example.com", "rank": 1, "x": 1 }] }),
            "links.0.property x should not exist",
        ),
        (
            json!({ "colour": "red" }),
            "property colour should not exist",
        ),
        (json!({ "author": "me" }), "author must be a UUID"),
        (json!({ "author": 7 }), "author must be a UUID"),
        (
            json!({ "source": { "kind": "file", "name": "" } }),
            "source.name must be longer than or equal to 1 characters",
        ),
    ] {
        assert_eq!(refused(draft.clone()).await, sentence, "{draft}");
    }
}

#[tokio::test]
async fn a_body_that_is_no_json_says_so() {
    let (status, problem) = post_to("/draft", "{\"title\":").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let sentence = problem["message"].as_str().expect("a sentence");
    assert!(
        sentence.starts_with("The request body is not valid JSON"),
        "{sentence}"
    );

    let form = Request::post("/draft").header("content-type", "text/plain");
    let (status, problem) = ask(form.body(Bytes::from("title=x")).expect("a request")).await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(problem["code"], "unsupported_media_type");

    assert_eq!(
        refused(json!([1])).await,
        "the request body must be an object"
    );
}

#[tokio::test]
async fn a_body_over_the_limit_is_refused_while_it_is_read() {
    let long = json!({ "title": "x".repeat(100) }).to_string();
    let body = Bytes::new(Limited::new(Bytes::from(long), 20));
    let (status, problem) = post_to("/draft", body).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(problem["code"], "body_too_large");
}

#[tokio::test]
async fn a_query_is_read_as_what_it_stands_for() {
    let (status, got) = read("/filter?days=7&open=true&tag=a&tag=b&tone=plain&other=1").await;
    assert_eq!(status, StatusCode::OK, "{got}");
    let expected = json!({ "days": 7, "open": true, "tag": ["a", "b"], "tone": "plain" });
    assert_eq!(got, expected);
    for (query, sentence) in [
        ("days=31", "days must not be greater than 30"),
        ("days=many", "days must be an integer number"),
        ("days=1&days=2", "days must be an integer number"),
        ("open=perhaps", "open must be a boolean value"),
        (
            "tone=loud",
            "tone must be one of the following values: plain, warm",
        ),
    ] {
        let (status, problem) = read(&format!("/filter?{query}")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(problem["message"], sentence, "{query}");
    }
}

#[tokio::test]
async fn a_page_of_a_list_has_limits() {
    assert_eq!(read("/page").await.1, json!([25, 0]));
    for (query, page) in [
        ("limit=200&offset=400", [200, 400]),
        ("limit=1&offset=2147483647", [1, 2_147_483_647]),
        ("limit=007&offset=0", [7, 0]),
    ] {
        let (status, got) = read(&format!("/page?{query}")).await;
        assert_eq!((status, got), (StatusCode::OK, json!(page)), "{query}");
    }
}

/// The two sentences of the old product, which read only plain digits and kept an offset within 2,147,483,647.
#[tokio::test]
async fn a_page_that_is_not_plain_digits_or_too_far_is_refused_as_before() {
    let invalid = "Invalid page parameter.";
    let outside = "Page parameter outside supported range.";
    for (query, sentence) in [
        ("limit=%205", invalid),
        ("limit=5%20", invalid),
        ("limit=5.0", invalid),
        ("limit=%2B5", invalid),
        ("limit=1e2", invalid),
        ("limit=", invalid),
        ("limit=five", invalid),
        ("limit=5&limit=6", invalid),
        ("offset=-1", invalid),
        ("limit=0", outside),
        ("limit=201", outside),
        ("offset=2147483648", outside),
        ("offset=3000000000", outside),
        ("offset=99999999999999999999", outside),
        ("limit=0&offset=x", outside),
        ("limit=x&offset=3000000000", invalid),
    ] {
        let (status, problem) = read(&format!("/page?{query}")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{query}");
        assert_eq!(problem["message"], sentence, "{query}");
    }
}

#[tokio::test]
async fn a_value_in_the_address_that_is_no_id_or_no_number_is_a_problem() {
    let id = Uuid::from_u128(1);
    let no_id = "Validation failed (uuid is expected)";
    let no_number = "Validation failed (numeric string is expected)";
    for (path, sentence) in [
        ("/one/x".to_owned(), no_id),
        ("/one/x/at/1".to_owned(), no_id),
        (format!("/one/{id}/at/first"), no_number),
        (format!("/one/{id}/at/-1"), no_number),
    ] {
        let (status, problem) = read(&path).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(problem["message"], sentence, "{path}");
    }
}
