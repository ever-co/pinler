// SPDX-License-Identifier: Apache-2.0
//! Modules put together into one API.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::HashMap;
use std::io::Write as _;
use std::sync::Arc;

use axum::Json;
use axum::body::{Body, to_bytes};
use axum::extract::State;
use axum::http::request::Parts;
use axum::http::{Request, Response, StatusCode};
use ever_pinler_api::{Api, ApiProblems, ModuleRoutes, assemble};
use ever_pinler_auth::{CredentialProvider, Grants, Guard, GuardParts};
use ever_pinler_core::access::{AccessRule, CredentialNeed};
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::SystemClock;
use ever_pinler_core::name::{LinkKind, ModuleId, ToolName};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{
    AllOn, Body as ApiBody, ModuleRouter, OperationPolicy, OtherOrigins, PROBLEM_MEDIA_TYPE,
    RateClass, RateLimits, routes,
};
use ever_pinler_plugin_api::tool::{ToolNote, ToolPolicy};
use flate2::Compression;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tower::ServiceExt as _;
use utoipa::ToSchema;

const NOTES: ModuleId = ModuleId::from_static("notes");
const WORDS: ModuleId = ModuleId::from_static("words");

/// Knows nobody.
struct Nobody;

#[async_trait]
impl CredentialProvider for Nobody {
    async fn resolve(&self, _: &Parts, _: &CredentialNeed) -> Result<Option<Principal>, Problem> {
        Ok(None)
    }
}

fn guard() -> Guard {
    Guard::new(GuardParts {
        provider: Arc::new(Nobody),
        grants: Grants::default(),
        switches: Arc::new(AllOn),
        limits: RateLimits::new(HashMap::new(), Arc::new(SystemClock)),
        origins: OtherOrigins::default(),
        demo: false,
        body_bytes: 1024,
    })
}

#[derive(Serialize, Deserialize, ToSchema)]
struct Note {
    text: String,
}

mod other {
    use super::{Deserialize, Serialize, ToSchema};

    #[derive(Serialize, Deserialize, ToSchema)]
    pub(super) struct Note {
        text: String,
        page: u32,
    }
}

#[utoipa::path(get, path = "/v1/notes/{id}", operation_id = "readNote", responses((status = 200, body = Note)))]
async fn read_note(State(text): State<&'static str>) -> Json<Note> {
    let text = text.to_owned();
    Json(Note { text })
}

#[utoipa::path(put, path = "/v1/notes/{id}", operation_id = "changeNote", request_body = Note, responses((status = 200)))]
async fn change_note(ApiBody(note): ApiBody<Note>) -> String {
    note.text
}

#[utoipa::path(delete, path = "/v1/notes/{id}", operation_id = "deleteNote", responses((status = 200)))]
async fn delete_note() {}

#[utoipa::path(delete, path = "/v1/notes/{note}", operation_id = "readNote", request_body = other::Note, responses((status = 200)))]
async fn second_note() {}

fn open(tool: &'static str) -> OperationPolicy {
    OperationPolicy::new(
        AccessRule::anyone(),
        ToolNote::new(ToolName::from_static(tool)),
    )
}

fn notes() -> ModuleRoutes {
    let router = ModuleRouter::new()
        .route(routes!(read_note), open("read_note"))
        .route(routes!(change_note), open("change_note"));
    ModuleRoutes::new(NOTES, router, "hello")
}

async fn ask(api: &Api, request: Request<Body>) -> Response<Body> {
    let answer = api.router.clone().oneshot(request).await;
    answer.expect("a router always answers")
}

async fn problem(answer: Response<Body>) -> (StatusCode, Value) {
    let status = answer.status();
    assert_eq!(answer.headers()["content-type"], PROBLEM_MEDIA_TYPE);
    let body = to_bytes(answer.into_body(), 4096).await.expect("a body");
    (status, serde_json::from_slice(&body).expect("a problem"))
}

#[tokio::test]
async fn two_modules_share_an_address_and_answer_in_one_api() {
    let delete = ModuleRouter::new().route(routes!(delete_note), open("delete_note"));
    let words = ModuleRoutes::new(WORDS, delete, ());
    let api = assemble(vec![notes(), words], &guard()).expect("an api");
    for method in ["GET", "DELETE"] {
        let asked = Request::builder().method(method).uri("/v1/notes/1");
        let answer = ask(&api, asked.body(Body::empty()).expect("a request")).await;
        assert_eq!(answer.status(), StatusCode::OK, "{method}");
    }
    let item = &api.document.paths.paths["/v1/notes/{id}"];
    assert!(item.get.is_some() && item.put.is_some() && item.delete.is_some());
}

#[tokio::test]
async fn an_unknown_address_and_an_unknown_method_read_the_same_sentence() {
    let api = assemble(vec![notes()], &guard()).expect("an api");
    for (method, path) in [("GET", "/v1/nothing?x=1"), ("PATCH", "/v1/notes/1")] {
        let asked = Request::builder().method(method).uri(path);
        let answer = ask(&api, asked.body(Body::empty()).expect("a request")).await;
        let (status, problem) = problem(answer).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(problem["message"], format!("Cannot {method} {path}"));
    }
}

#[tokio::test]
async fn a_refusal_of_the_framework_is_a_problem_too() {
    let api = assemble(vec![notes()], &guard()).expect("an api");
    let asked = Request::put("/v1/notes/1").header("content-type", "application/json");
    let answer = ask(&api, asked.body(Body::from("{")).expect("a request")).await;
    let (status, problem) = problem(answer).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(problem["code"], "bad_request");
}

#[test]
fn every_clash_names_both_modules() {
    let second = ModuleRouter::new().route(routes!(second_note), open("read_note"));
    let words = ModuleRoutes::new(WORDS, second, ());
    let refused = assemble(vec![notes(), words], &guard());
    let ApiProblems(problems) = refused.expect_err("they clash");
    assert_eq!(
        problems,
        [
            "words: /v1/notes/{note} is taken by /v1/notes/{id} of notes",
            "words: the operation readNote is taken by the operation readNote of notes",
            "words: the tool read_note is taken by the tool read_note of notes",
            "words: the schema Note of notes is another one",
        ]
    );
}

#[test]
fn a_route_that_opens_a_link_takes_the_limit_of_attempts() {
    let link = |rate| {
        let rule = AccessRule::link(LinkKind::from_static("report"));
        OperationPolicy::new(rule, ToolPolicy::exempt("A link is for people.")).rate(rate)
    };
    let fast = ModuleRouter::new().route(routes!(read_note), link(RateClass::Standard));
    let refused = assemble(vec![ModuleRoutes::new(NOTES, fast, "hello")], &guard());
    let ApiProblems(problems) = refused.expect_err("a link without the limit");
    assert_eq!(
        problems,
        ["notes: GET /v1/notes/{id} opens a link, so it takes the limit of attempts"]
    );
    let slow = ModuleRouter::new().route(routes!(read_note), link(RateClass::Attempt));
    let api = assemble(vec![ModuleRoutes::new(NOTES, slow, "hello")], &guard());
    assert!(api.is_ok());
}

#[test]
fn a_server_without_modules_has_an_empty_api() {
    let api = assemble(Vec::new(), &guard()).expect("an api");
    assert!(api.document.paths.paths.is_empty());
}

#[tokio::test]
async fn a_read_that_did_not_change_is_not_sent_again() {
    let api = assemble(vec![notes()], &guard()).expect("an api");
    let read = |known: &str| {
        let read = Request::get("/v1/notes/1").header("if-none-match", known);
        read.body(Body::empty()).expect("a request")
    };
    let first = ask(&api, read("W/\"other\"")).await;
    assert_eq!(first.status(), StatusCode::OK);
    let mark = first.headers()["etag"].to_str().expect("a mark").to_owned();
    assert_ne!(body_of(first).await, b"");

    let again = ask(&api, read(&format!("\"other\", {mark}"))).await;
    assert_eq!(again.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(again.headers()["etag"], mark.as_str());
    assert!(!again.headers().contains_key("content-type"));
    assert_eq!(body_of(again).await, b"");
}

async fn body_of(answer: Response<Body>) -> Vec<u8> {
    let body = to_bytes(answer.into_body(), 4096).await.expect("a body");
    body.to_vec()
}

/// `{"text":"packed"}` followed by `spaces`, as gzip.
fn packed(spaces: usize) -> Vec<u8> {
    let mut packed = GzEncoder::new(Vec::new(), Compression::best());
    packed.write_all(br#"{"text":"packed"}"#).expect("room");
    packed.write_all(&vec![b' '; spaces]).expect("room");
    packed.finish().expect("room")
}

#[tokio::test]
async fn a_compressed_body_is_read_and_its_real_length_counts() {
    let api = assemble(vec![notes()], &guard()).expect("an api");
    let change = |packing: &str, body: Vec<u8>| {
        Request::put("/v1/notes/1")
            .header("content-type", "application/json")
            .header("content-encoding", packing)
            .header("content-length", body.len())
            .body(Body::from(body))
            .expect("a request")
    };
    let answer = ask(&api, change("gzip", packed(0))).await;
    assert_eq!(answer.status(), StatusCode::OK);
    assert_eq!(body_of(answer).await, b"packed");

    let bomb = packed(100_000);
    assert!(bomb.len() < 1024, "it must look small: {}", bomb.len());
    let (status, refused) = problem(ask(&api, change("gzip", bomb)).await).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(refused["message"], "request entity too large");

    let (status, _) = problem(ask(&api, change("gzip", b"no gzip".to_vec())).await).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, refused) = problem(ask(&api, change("zstd", Vec::new())).await).await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(refused["message"], "unsupported content encoding \"zstd\"");
}
